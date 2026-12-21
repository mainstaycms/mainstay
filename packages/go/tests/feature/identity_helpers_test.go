package feature_test

import (
	"database/sql"
	"encoding/base64"
	"fmt"
	"net/url"
	"regexp"
	"slices"
	"strings"
	"testing"

	"go.laravel.com/db"
	"go.laravel.com/laraveltest"
	"go.laravel.com/mailtest"
	"go.laravel.com/webtest"
	"golang.org/x/crypto/argon2"

	"mainstay/actions"
	"mainstay/content"
	"mainstay/services"
	"mainstay/tests"
)

const (
	adminRoot  = "/admin"
	appOrigin  = "https://cms.example.test"
	sessionKey = "mainstay_session"
)

type account struct {
	id                          int64
	email, name, role, password string
}

// The accounts the identity tests sign in as, each its own so that one test's
// throttle and links never meet another's.
var (
	sam          = account{1001, "sam@example.test", "Sam Session", "editor", "fake test password sam"}
	manager      = account{1002, "manager@example.test", "Mona Manager", "administrator", "fake test password manager"}
	limited      = account{1003, "limited@example.test", "Lior Limited", "account_manager", "fake test password limited"}
	invitee      = account{1004, "invitee@example.test", "Ines Invitee", "editor", ""}
	invitedAdmin = account{1005, "invited-admin@example.test", "Ivo Invited", "administrator", ""}
)

var identityAccounts = []account{sam, manager, limited, invitee, invitedAdmin}

// identityClient is a client whose database holds the accounts above, whose
// mail is kept for the test to read, and whose app is served at appOrigin.
func identityClient(t *testing.T) (*laraveltest.Client, *mailtest.Fake) {
	t.Helper()
	client := identityClientWithoutMailFake(t)

	return client, mailtest.New(client)
}

// identityClientWithoutMailFake sends its mail to the SMTP server of the app's
// settings, where nothing listens.
func identityClientWithoutMailFake(t *testing.T) *laraveltest.Client {
	t.Helper()
	client := tests.New(t, laraveltest.Env(map[string]string{"APP_URL": appOrigin, "MAIL_MAILER": "smtp", "MAIL_PORT": "1"}))

	users := make([]content.IdentityAccount, len(identityAccounts))
	for i, held := range identityAccounts {
		users[i] = content.IdentityAccount{ID: held.id, Email: held.email, Name: held.name, Role: held.role}
		if held.password != "" {
			users[i].Password = &identityAccounts[i].password
		}
	}
	file := content.Identity{
		Roles: []content.SeedRole{
			{Name: "administrator", Capabilities: []string{"*"}},
			{Name: "editor", Capabilities: []string{"edit_entries", "publish_entries"}},
			{Name: "account_manager", Capabilities: []string{"manage_users"}},
		},
		Users: users,
	}
	if err := actions.LoadIdentity(client.Context(), services.From(client.Context()).Hasher, file); err != nil {
		t.Fatal(err)
	}

	return client
}

// browser is another person's browser: its own cookies, redirects not followed,
// and no word that a request is from the app's own page, which the test client
// gives every request unless told otherwise.
func browser(client *laraveltest.Client) *laraveltest.Client {
	return client.NewBrowser().WithoutRedirects().WithHeader("Sec-Fetch-Site", "none")
}

var tokenInput = regexp.MustCompile(`<input type="hidden" name="_token" value="([^"]*)">`)

func formTokenOf(t *testing.T, page *webtest.Response) string {
	t.Helper()
	found := tokenInput.FindStringSubmatch(page.Body)
	if found == nil {
		t.Fatalf("the page holds no form token:\n%s", page.Body)
	}

	return found[1]
}

// submit fetches the form's page and posts the form from it, with its token.
func submit(t *testing.T, client *laraveltest.Client, formPath, action string, fields url.Values) *webtest.Response {
	t.Helper()
	page := client.Get(formPath).AssertOK()
	fields.Set("_token", formTokenOf(t, page))

	return client.Post(action, fields)
}

func signIn(t *testing.T, client *laraveltest.Client, held account, password string, extra ...string) *webtest.Response {
	t.Helper()
	fields := url.Values{"email": {held.email}, "password": {password}}
	for i := 0; i+1 < len(extra); i += 2 {
		fields.Set(extra[i], extra[i+1])
	}

	return submit(t, client, adminRoot+"/login", adminRoot+"/login", fields)
}

// signedInAs is the name the admin's root shows, or "" when it sends the browser to sign in.
func signedInAs(t *testing.T, client *laraveltest.Client) string {
	t.Helper()
	page := client.Get(adminRoot)
	if page.Status == 302 {
		page.AssertRedirect(adminRoot + "/login")

		return ""
	}
	page.AssertOK()
	for _, held := range append(slices.Clone(identityAccounts), frameAccounts...) {
		if strings.Contains(page.Body, ">"+held.name+"<") {
			return held.email
		}
	}
	t.Fatalf("the admin names no account of the test:\n%s", page.Body)

	return ""
}

func dbExec(client *laraveltest.Client, query string, args ...any) (sql.Result, error) {
	return db.Exec(client.Context(), query, args...)
}

func storedPassword(t *testing.T, client *laraveltest.Client, id int64) string {
	t.Helper()
	var rows []struct {
		Password string `db:"password"`
	}
	if err := db.Table("mainstay_users").Select("password").Where("id", "=", id).GetInto(client.Context(), &rows); err != nil || len(rows) != 1 {
		t.Fatalf("%v %v", rows, err)
	}

	return rows[0].Password
}

// olderHash is a hash of the password with the parameters the prefix names.
func olderHash(t *testing.T, password, prefix string) string {
	t.Helper()
	parameters := strings.Split(prefix, "$")[3]
	var memory, passes uint32
	var lanes uint8
	if _, err := fmt.Sscanf(parameters, "m=%d,t=%d,p=%d", &memory, &passes, &lanes); err != nil {
		t.Fatal(err)
	}
	salt, _ := base64.RawStdEncoding.DecodeString(strings.Split(prefix, "$")[4])

	return prefix[:strings.LastIndex(prefix, "$")+1] + base64.RawStdEncoding.EncodeToString(argon2.IDKey([]byte(password), salt, passes, memory, lanes, 32))
}

func dbValues(pairs ...any) db.Values {
	values := db.Values{}
	for i := 0; i+1 < len(pairs); i += 2 {
		values[pairs[i].(string)] = pairs[i+1]
	}

	return values
}
