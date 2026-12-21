package feature_test

import (
	"bytes"
	"context"
	"net/http"
	"net/url"
	"os"
	"strconv"
	"strings"
	"testing"

	"go.laravel.com/db"
	"go.laravel.com/laraveltest"
	"go.laravel.com/schema"

	"mainstay/access"
	"mainstay/actions"
	"mainstay/content"
	"mainstay/services"
	"mainstay/tests"
)

func invite(t *testing.T, browser *laraveltest.Client, id int64) int {
	t.Helper()

	return submit(t, browser, adminRoot, adminRoot+"/users/"+strconv.FormatInt(id, 10)+"/invite", url.Values{}).Status
}

func signedInBrowser(t *testing.T, client *laraveltest.Client, held account) *laraveltest.Client {
	t.Helper()
	signedIn := browser(client)
	signIn(t, signedIn, held, held.password).AssertRedirect(adminRoot)

	return signedIn
}

func TestAnAccountThatMayManageAccountsInvitesOneWithNoPasswordEachLinkReplacingTheLast(t *testing.T) {
	client, fake := identityClient(t)
	const chosenPassword = "an invited fake password"

	answer := submit(t, signedInBrowser(t, client, manager), adminRoot, adminRoot+"/users/"+strconv.FormatInt(invitee.id, 10)+"/invite", url.Values{})
	answer.AssertRedirect(adminRoot + "/users/" + strconv.FormatInt(invitee.id, 10))
	invite(t, signedInBrowser(t, client, manager), invitee.id)

	mails := mailsTo(fake, invitee.email)
	if len(mails) != 2 {
		t.Fatalf("%d mails", len(mails))
	}
	last := mails[1]
	if last.Subject != "Your Mainstay account" || !strings.Contains(last.Text, manager.name) || !strings.Contains(last.Text, "60 minutes") {
		t.Fatalf("%+v", last)
	}
	superseded, current := linkOf(t, mails[0]), linkOf(t, last)

	refused := choose(t, browser(client), superseded, chosen(superseded.token, invitee.email, chosenPassword, chosenPassword))
	if strings.HasSuffix(refused.Header.Get("Location"), "/login") {
		t.Fatal("a superseded link was taken")
	}
	choose(t, browser(client), current, chosen(current.token, invitee.email, chosenPassword, chosenPassword)).AssertRedirect(adminRoot + "/login")
	signIn(t, browser(client), invitee, chosenPassword).AssertRedirect(adminRoot)
}

func TestAnInvitationIsRefusedAndNothingMailedForWhoMayNotSendIt(t *testing.T) {
	client, fake := identityClient(t)

	guest := browser(client)
	submit(t, guest, adminRoot+"/login", adminRoot+"/users/"+strconv.FormatInt(invitedAdmin.id, 10)+"/invite", url.Values{}).AssertRedirect(adminRoot + "/login")

	if got := invite(t, signedInBrowser(t, client, sam), invitedAdmin.id); got != http.StatusNotFound {
		t.Errorf("an account without manage_users: %d", got)
	}
	if got := invite(t, signedInBrowser(t, client, sam), 999_999); got != http.StatusNotFound {
		t.Errorf("an account without manage_users, for no account: %d", got)
	}
	if got := invite(t, signedInBrowser(t, client, limited), invitedAdmin.id); got != http.StatusForbidden {
		t.Errorf("an account that does not cover the invited: %d", got)
	}
	if got := invite(t, signedInBrowser(t, client, limited), invitee.id); got != http.StatusForbidden {
		t.Errorf("an account that holds less than the invited's role: %d", got)
	}

	signedUp := signedInBrowser(t, client, manager)
	if got := submit(t, signedUp, adminRoot, adminRoot+"/users/"+strconv.FormatInt(sam.id, 10)+"/invite", url.Values{}); got.Status != http.StatusFound || got.Header.Get("Location") != adminRoot {
		t.Errorf("an account with a password is sent to the admin: %d %s", got.Status, got.Header.Get("Location"))
	}
	for _, id := range []string{"999999", "0", "-1", "abc", "99999999999999999999"} {
		if got := submit(t, signedUp, adminRoot, adminRoot+"/users/"+id+"/invite", url.Values{}).Status; got != http.StatusNotFound {
			t.Errorf("id %s: %d", id, got)
		}
	}
	signedUp.Get(adminRoot + "/users/" + strconv.FormatInt(invitee.id, 10) + "/invite").AssertStatus(http.StatusNotFound)

	fake.AssertNothingSent()
}

func TestSigningInNeedsNoCapabilityAndAnAccountWithNoneStillSignsIn(t *testing.T) {
	client, _ := identityClient(t)
	signIn(t, browser(client), limited, limited.password).AssertRedirect(adminRoot)
}

func TestNothingAClientSendsIsAServerFault(t *testing.T) {
	client, _ := identityClient(t)
	signedUp := signedInBrowser(t, client, manager)
	bodies := map[string][]byte{
		"json":            []byte(`{"email":["a"],"password":{"x":1},"_token":5}`),
		"array":           []byte(`[1,2,3]`),
		"truncated":       []byte(`{"email":`),
		"null":            []byte(`null`),
		"bytes":           {0xff, 0xfe, 0x00, 0x80},
		"nested form":     []byte(`email[a][b][c]=1&password[]=1&_token[]=x`),
		"invalid escapes": []byte(`email=%zz&password=%`),
		"empty":           nil,
	}
	paths := []string{"/login", "/logout", "/forgot-password", "/reset-password", "/users/1002/invite", "/users/abc/invite", "/nothing", "/reset-password/%00", "/reset-password/" + strings.Repeat("a", 5000)}
	types := []string{"application/x-www-form-urlencoded", "application/json", "multipart/form-data; boundary=x", "text/plain", ""}

	for _, who := range []*laraveltest.Client{browser(client).WithHeader("Sec-Fetch-Site", "same-origin"), signedUp.WithHeader("Sec-Fetch-Site", "same-origin")} {
		for _, path := range paths {
			for name, body := range bodies {
				for _, kind := range types {
					got := who.PostBody(adminRoot+path, kind, body)
					if got.Status >= 500 {
						t.Errorf("POST %s as %s with %s: %d", path, name, kind, got.Status)
					}
				}
			}
			for _, method := range []string{http.MethodGet, http.MethodPut, http.MethodDelete, http.MethodPatch} {
				request, _ := http.NewRequest(method, adminRoot+path, bytes.NewReader([]byte("x=1")))
				if got := who.Do(request); got.Status >= 500 {
					t.Errorf("%s %s: %d", method, path, got.Status)
				}
			}
		}
	}
}

func TestABodyBeyondTheLimitIsRefusedNotRead(t *testing.T) {
	client, _ := identityClient(t)
	big := url.Values{"email": {sam.email}, "password": {strings.Repeat("x", 2<<20)}}
	got := browser(client).WithHeader("Sec-Fetch-Site", "same-origin").PostBody(adminRoot+"/login", "application/x-www-form-urlencoded", []byte(big.Encode()))
	if got.Status != http.StatusRequestEntityTooLarge {
		t.Fatalf("%d", got.Status)
	}
}

func TestALongPasswordUnderTheLimitIsAPassword(t *testing.T) {
	client, fake := identityClient(t)
	long := strings.Repeat("x", 500_000)
	askForLink(t, client, sam.email)
	got := linkOf(t, mailsTo(fake, sam.email)[0])

	choose(t, browser(client), got, chosen(got.token, sam.email, long, long)).AssertRedirect(adminRoot + "/login")
	signIn(t, browser(client), sam, long).AssertRedirect(adminRoot)
	signIn(t, browser(client), sam, long[1:]).AssertRedirect(adminRoot + "/login")
}

func TestWhoMayInviteWhomFollowsWhatAnAccountCanHandOut(t *testing.T) {
	client, _ := identityClient(t)
	holdings, found, err := actions.HoldingsOf(client.Context(), limited.id)
	if err != nil || !found || !holdings.MayManageUsers() || holdings.Covers(services.From(client.Context()).Types, mustHoldings(t, client, manager.id)) {
		t.Fatalf("%+v %v %v", holdings, found, err)
	}
}

func mustHoldings(t *testing.T, client *laraveltest.Client, id int64) (held access.Account) {
	t.Helper()
	held, found, err := actions.HoldingsOf(client.Context(), id)
	if err != nil || !found {
		t.Fatal(found, err)
	}

	return held
}

func TestTheIdentityFileLoadsEachAccountAtItsIdWithAHashOfItsOwnForEachPassword(t *testing.T) {
	client := tests.New(t)
	data, err := os.ReadFile("../../../../contract/fixtures/identity.json")
	if err != nil {
		t.Fatal(err)
	}
	file, err := content.ParseIdentity(data, []string{"administrator", "editor", "article_editor", "viewer"})
	if err != nil {
		t.Fatal(err)
	}
	// The roles of the contract's seed, which this test does not load: PostgreSQL's
	// sequence of accounts would meet the ids the file gives.
	file.Roles = append(file.Roles,
		content.SeedRole{Name: "administrator", Capabilities: []string{"*"}},
		content.SeedRole{Name: "editor", Capabilities: []string{"edit_entries"}},
		content.SeedRole{Name: "article_editor", Capabilities: []string{"edit_articles"}},
		content.SeedRole{Name: "viewer", Capabilities: []string{}})
	if err := actions.LoadIdentity(client.Context(), services.From(client.Context()).Hasher, file); err != nil {
		t.Fatal(err)
	}

	seen := map[string]bool{}
	for _, held := range file.Users {
		stored, err := actions.FindAccount(client.Context(), held.ID)
		if err != nil || stored == nil || stored.Email != held.Email || stored.Name != held.Name {
			t.Fatalf("%+v %v", stored, err)
		}
		if held.Password == nil {
			if stored.HasPassword() {
				t.Errorf("%s has a password", held.Email)
			}

			continue
		}
		if !strings.HasPrefix(*stored.Password, "$argon2id$v=19$m=47104,t=1,p=1$") || seen[*stored.Password] {
			t.Errorf("%s: %s", held.Email, *stored.Password)
		}
		seen[*stored.Password] = true
	}
	client.AssertDatabaseHas("mainstay_roles", db.Values{"name": "account_manager"})
}

func TestTheIdentityFileRefusesWhatReferToNothing(t *testing.T) {
	for _, document := range []string{
		`{"users":[{"id":1,"email":"a@example.test","name":"A","role":"nothing","password":null}]}`,
		`{"users":[{"id":1,"email":"A@example.test","name":"A","role":"editor","password":null}]}`,
		`{"users":[{"id":0,"email":"a@example.test","name":"A","role":"editor","password":null}]}`,
		`{"users":[{"id":1,"email":"a@example.test","name":"A","role":"editor"},{"id":1,"email":"b@example.test","name":"B","role":"editor"}]}`,
		`{"extra":1}`,
	} {
		if _, err := content.ParseIdentity([]byte(document), []string{"editor"}); err == nil {
			t.Errorf("taken: %s", document)
		}
	}
}

func TestAccountsAreMadeOnTheServerWithAPasswordAskedForTwice(t *testing.T) {
	client := tests.New(t)
	seeded(t, client)

	client.Command("mainstay:user First@Example.test --role=administrator --name=First",
		answers("Password", "a first fake password", "Password again", "a first fake password")...).AssertSuccessful().
		AssertErrorOutputContains("first@example.test can sign in as administrator")
	signIn(t, browser(client), account{email: "first@example.test"}, "a first fake password").AssertRedirect(adminRoot)

	for line, wants := range map[string]string{
		"mainstay:user first@example.test --role=administrator --name=Again": "already has an account",
		"mainstay:user second@example.test --name=Second":                    "--role",
		"mainstay:user second@example.test --role=nothing --name=Second":     "no such role",
		"mainstay:user not-an-email --role=administrator --name=Second":      "not an email",
	} {
		client.Command(line).AssertFailed().AssertErrorOutputContains(wants)
	}
	client.Command("mainstay:user third@example.test --role=author --name=Third",
		answers("Password", "a third fake password", "Password again", "another fake password")...).AssertFailed().AssertErrorOutputContains("typed twice")
	client.Command("mainstay:user third@example.test --role=author --name=Third",
		answers("Password", "short", "Password again", "short")...).AssertFailed().AssertErrorOutputContains("at least 8")
	client.AssertDatabaseMissing("mainstay_users", db.Values{"email": "third@example.test"})
}

func TestAnAccountOfSliceSixteenGainsTheSignInColumnsAndKeepsItsRow(t *testing.T) {
	ctx := ownConnection(t)
	for _, table := range []string{"mainstay_password_resets", "mainstay_tokens", actions.SessionsTable, "mainstay_users", "mainstay_roles"} {
		if err := schema.DropIfExists(ctx, table); err != nil {
			t.Fatal(err)
		}
	}
	older := func() error {
		if err := schema.Create(ctx, "mainstay_roles", func(table *schema.Blueprint) {
			table.ID()
			table.String("name").Unique()
			table.JSON("capabilities")
		}); err != nil {
			return err
		}

		return schema.Create(ctx, "mainstay_users", func(table *schema.Blueprint) {
			table.ID()
			table.String("email").Unique()
			table.String("name")
			table.ForeignID("role_id")
			table.JSON("grants")
			table.JSON("denials")
			table.Foreign("role_id").References("mainstay_roles", "id")
		})
	}
	if err := older(); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() {
		// The connection is outside the test's transaction, so its rows stay.
		ctx := context.WithoutCancel(ctx)
		for _, table := range []string{"mainstay_users", "mainstay_roles"} {
			if _, err := db.Table(table).Delete(ctx); err != nil {
				t.Error(err)
			}
		}
	})
	if err := db.Table("mainstay_roles").Insert(ctx, db.Values{"id": 1, "name": "editor", "capabilities": db.NewJSON([]string{"edit_entries"})}); err != nil {
		t.Fatal(err)
	}
	if err := db.Table("mainstay_users").Insert(ctx, db.Values{"id": 7, "email": "old@example.test", "name": "Old", "role_id": 1, "grants": db.NewJSON([]string{}), "denials": db.NewJSON([]string{})}); err != nil {
		t.Fatal(err)
	}

	done, err := actions.Sync(ctx, nil)
	if err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(strings.Join(done, "\n"), "Added the sign-in columns to table mainstay_users") {
		t.Fatalf("%q", done)
	}
	for _, column := range []string{"password", "remember_token", "created_at", "updated_at"} {
		if has, err := schema.HasColumn(ctx, "mainstay_users", column); err != nil || !has {
			t.Fatalf("no %s (%v)", column, err)
		}
	}

	account, err := actions.FindAccountByEmail(ctx, "old@example.test")
	if err != nil || account == nil || account.ID != 7 || account.HasPassword() {
		t.Fatalf("%+v %v: the row is kept, with no password, so it signs in with nothing", account, err)
	}
	if again, err := actions.Sync(ctx, nil); err != nil || len(again) != 0 {
		t.Fatalf("%q %v", again, err)
	}
}

// answers are the replies a command is given to its questions, as pairs.
func answers(pairs ...string) []laraveltest.CommandOption {
	var options []laraveltest.CommandOption
	for i := 0; i+1 < len(pairs); i += 2 {
		options = append(options, laraveltest.Answer(pairs[i], pairs[i+1]))
	}

	return options
}

func TestAGuestsInviteWithNoNumberIsAGuestsToo(t *testing.T) {
	client, _ := identityClient(t)
	guest := browser(client)

	for _, id := range []string{"abc", "-1", "1e3"} {
		guest.Post(adminRoot+"/users/"+id+"/invite", url.Values{}).AssertStatus(419)
		submit(t, guest, adminRoot+"/login", adminRoot+"/users/"+id+"/invite", url.Values{}).AssertRedirect(adminRoot + "/login")
	}
	signedUp := signedInBrowser(t, client, manager)
	if got := submit(t, signedUp, adminRoot, adminRoot+"/users/%2B"+strconv.FormatInt(invitee.id, 10)+"/invite", url.Values{}); got.Status != http.StatusNotFound {
		t.Errorf("a signed id: %d", got.Status)
	}
}
