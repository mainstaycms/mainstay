package access_test

import (
	"net/http"
	"regexp"
	"slices"
	"testing"

	"go.laravel.com/web"

	"mainstay/access"
	"mainstay/content"
)

var memo = content.Type{
	Handle: "memo", Plural: "memos",
	Fields: []content.Field{{Name: "code", Type: content.Text, Internal: true}},
}

var types = content.Types{memo, {Handle: "note", Plural: "notes", Public: true}}

func TestOnlyATokenReadsAPrivateTypeAndOnlyAnEditorItsInternalFields(t *testing.T) {
	if _, mayRead := (access.Caller{}).View(memo); mayRead {
		t.Error("nobody read a private type")
	}

	admin := []string{content.Every}
	for _, row := range []struct {
		name            string
		account         access.Account
		token           []string
		seesTheInternal bool
	}{
		{"no capability", access.Account{Role: admin}, nil, false},
		{"everything", access.Account{Role: admin}, admin, true},
		{"another verb", access.Account{Role: admin}, []string{"publish_entries"}, false},
		{"names that differ", access.Account{Role: []string{"edit_memos"}}, []string{"edit_entries"}, true},
		{"granted", access.Account{Grants: []string{"edit_memos"}}, []string{"edit_memos"}, true},
		{"a granted *", access.Account{Grants: admin}, admin, false},
		{"denied one form", access.Account{Role: admin, Denials: []string{"edit_entries"}}, []string{"edit_memos"}, false},
		{"a token past its account", access.Account{}, admin, false},
		{"another case", access.Account{Role: admin}, []string{"Edit_memos"}, false},
	} {
		view, mayRead := access.TokenCaller(row.account, row.token).View(memo)
		if !mayRead || (len(view.Fields) == 1) != row.seesTheInternal {
			t.Errorf("%s: read %v with fields %v", row.name, mayRead, view.Fields)
		}
	}
	if len(memo.Fields) != 1 {
		t.Error("a view changed the declaration")
	}
}

func TestACreateNeedsBothEditAndPublishThroughAccountAndToken(t *testing.T) {
	admin := []string{content.Every}
	status := func(caller access.Caller) int {
		if err := caller.AuthorizeCreate(memo); err != nil {
			return web.StatusOf(err)
		}

		return http.StatusCreated
	}

	if got := status(access.Caller{}); got != http.StatusUnauthorized {
		t.Errorf("nobody: %d", got)
	}
	for _, row := range []struct {
		name    string
		account access.Account
		token   []string
		want    int
	}{
		{"everything", access.Account{Role: admin}, admin, 201},
		{"each verb in another form", access.Account{Role: []string{"edit_memos", "publish_entries"}}, []string{"edit_entries", "publish_memos"}, 201},
		{"granted", access.Account{Grants: []string{"edit_memos", "publish_memos"}}, admin, 201},
		{"a token with edit only", access.Account{Role: admin}, []string{"edit_entries"}, 403},
		{"a token with publish only", access.Account{Role: admin}, []string{"publish_entries"}, 403},
		{"an account with edit only", access.Account{Role: []string{"edit_memos"}}, admin, 403},
		{"publish denied", access.Account{Role: admin, Denials: []string{"publish_entries"}}, admin, 403},
		{"edit denied", access.Account{Role: admin, Denials: []string{"edit_memos"}}, admin, 403},
		{"another type", access.Account{Role: []string{"edit_notes", "publish_notes"}}, admin, 403},
	} {
		if got := status(access.TokenCaller(row.account, row.token)); got != row.want {
			t.Errorf("%s: got %d, want %d", row.name, got, row.want)
		}
	}
}

func TestWhatAnAccountCanPutOnAToken(t *testing.T) {
	admin := access.Account{Role: []string{content.Every}}
	restricted := access.Account{Role: []string{content.Every}, Denials: []string{"edit_notes"}}
	oneType := access.Account{Role: []string{"edit_memos"}}
	starred := access.Account{Grants: []string{content.Every}}

	for _, row := range []struct {
		account   access.Account
		requested []string
		stored    []string
	}{
		{admin, nil, []string{}},
		{admin, []string{"edit_memos", "*", "edit_memos"}, []string{"*"}},
		{admin, []string{"edit_memos", "edit_memos"}, []string{"edit_memos"}},
		{restricted, []string{"edit_memos", "manage_users", "publish_entries"}, []string{"edit_memos", "manage_users", "publish_entries"}},
		{restricted, []string{"*"}, nil},
		{restricted, []string{"edit_entries"}, nil},
		{restricted, []string{"edit_notes"}, nil},
		{oneType, []string{"edit_entries"}, nil},
		{oneType, []string{"publish_memos"}, nil},
		{oneType, []string{"manage_users"}, nil},
		{starred, []string{"*"}, nil},
		{admin, []string{""}, nil},
		{admin, []string{"edit_pages"}, nil},
		{admin, []string{"Edit_memos"}, nil},
		{admin, []string{"*", "edit_pages"}, nil},
	} {
		stored, err := access.TokenCapabilities(types, row.account, row.requested)
		if (err != nil) != (row.stored == nil) || !slices.Equal(stored, row.stored) {
			t.Errorf("%q of %+v: got %q, %v, want %q", row.requested, row.account, stored, err, row.stored)
		}
	}
}

func TestASecretIsFreshAndStoredAsSHA384(t *testing.T) {
	first, second := access.NewSecret(), access.NewSecret()
	if !regexp.MustCompile(`^mst_[A-Za-z0-9]{48}$`).MatchString(first) || first == second {
		t.Errorf("got %q and %q", first, second)
	}

	const ofABC = "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7"
	if got := access.HashSecret("abc"); got != ofABC {
		t.Errorf("got %s", got)
	}
}
