package feature_test

import (
	"bytes"
	"net/url"
	"os"
	"regexp"
	"slices"
	"strings"
	"testing"

	"go.laravel.com/laraveltest"
	"go.laravel.com/mailtest"
	"go.laravel.com/webtest"

	"mainstay/actions"
	"mainstay/content"
	"mainstay/services"
	"mainstay/tests"
)

const distFolder = "../../../cms/dist"

// The accounts the frame's tests sign in as, one for each thing a test changes.
var (
	viewer   = account{2001, "viewer@example.test", `Vic <Viewer> & "Co"`, "viewer", "fake test password viewer"}
	scribe   = account{2002, "writer@example.test", "Wes Writer", "article_editor", "fake test password writer"}
	setter   = account{2003, "setter@example.test", "Sia Setter", "settings_manager", "fake test password setter"}
	denied   = account{2004, "denied@example.test", "Dee Denied", "administrator", "fake test password denied"}
	renamer  = account{2005, "renamer@example.test", "Rena Renamer", "editor", "fake test password renamer"}
	guesser  = account{2006, "guesser@example.test", "Gus Guesser", "editor", "fake test password guesser"}
	neighbor = account{2007, "neighbor@example.test", "Nell Neighbor", "editor", "fake test password neighbor"}
)

var frameAccounts = []account{viewer, scribe, setter, denied, renamer, guesser, neighbor}

// frameClient is a client whose database holds the accounts above and whose
// mail is kept for the test to read.
func frameClient(t *testing.T) (*laraveltest.Client, *mailtest.Fake) {
	t.Helper()
	client := tests.New(t, laraveltest.Env(map[string]string{"APP_URL": appOrigin, "MAIL_MAILER": "smtp", "MAIL_PORT": "1", "MAINSTAY_DIST": distFolder}))

	held := slices.Clone(frameAccounts)
	users := make([]content.IdentityAccount, len(held))
	for i, one := range held {
		users[i] = content.IdentityAccount{ID: one.id, Email: one.email, Name: one.name, Role: one.role, Password: &held[i].password}
	}
	users[3].Denials = []string{"edit_blog_posts", "manage_settings"}
	file := content.Identity{
		Roles: []content.SeedRole{
			{Name: "administrator", Capabilities: []string{"*"}},
			{Name: "editor", Capabilities: []string{"edit_entries"}},
			{Name: "viewer", Capabilities: []string{}},
			{Name: "article_editor", Capabilities: []string{"edit_articles"}},
			{Name: "settings_manager", Capabilities: []string{"manage_settings"}},
		},
		Users: users,
	}
	if err := actions.LoadIdentity(client.Context(), services.From(client.Context()).Hasher, file); err != nil {
		t.Fatal(err)
	}

	return client, mailtest.New(client)
}

var linkOnPage = regexp.MustCompile(`<a href="([^"]*)"`)

func linksOf(page *webtest.Response) []string {
	var found []string
	for _, match := range linkOnPage.FindAllStringSubmatch(page.Body, -1) {
		found = append(found, match[1])
	}

	return found
}

// withoutToken is a page with its form token taken out, so two pages of one
// session compare as what they show.
func withoutToken(t *testing.T, page *webtest.Response) string {
	t.Helper()

	return strings.ReplaceAll(page.Body, formTokenOf(t, page), "<token>")
}

func TestEveryPageIsDrawnInTheFrameWithTheAccountEscaped(t *testing.T) {
	client, _ := frameClient(t)
	page := signedInBrowser(t, client, viewer).Get(adminRoot).AssertOK()

	for _, hook := range []string{
		`<!DOCTYPE html>`, `<html lang="en"`, `<meta charset="utf-8">`, `name="viewport" content="width=device-width, initial-scale=1"`,
		`<title>Mainstay</title>`, `<link rel="stylesheet" href="/vendor/mainstay/mainstay.css">`, `<script type="module" src="/vendor/mainstay/mainstay.js">`,
		`<nav aria-label="Sections"`, `<nav aria-label="Breadcrumb"`, `<nav aria-label="Main"`, `data-command-center`, `data-command-field`,
		`<details data-dropdown`, `data-sign-out`, `target="_blank" rel="noreferrer"`, `href="/admin/account"`, `href="/admin/account/tokens"`,
	} {
		if !strings.Contains(page.Body, hook) {
			t.Errorf("the dashboard lacks %s", hook)
		}
	}
	if strings.Contains(page.Body, viewer.name) || !strings.Contains(page.Body, "Vic &lt;Viewer&gt; &amp; &#34;Co&#34;") {
		t.Errorf("the account's name is not escaped:\n%s", page.Body)
	}
	if strings.Count(page.Body, `aria-current="page"`) != 2 { // the breadcrumb's and Dashboard's
		t.Errorf("one item and the trail are current:\n%s", page.Body)
	}
}

func TestTheNavigationAndTheCommandsFollowWhatTheAccountMayDo(t *testing.T) {
	client, _ := frameClient(t)

	for held, want := range map[account]struct{ present, absent []string }{
		viewer: {[]string{"/admin/media"}, []string{"/admin/article", "/admin/settings", "/admin/users", "/admin/banner"}},
		scribe: {[]string{"/admin/article", "/admin/media", `"id":"new-article"`}, []string{"/admin/blog_post", "/admin/settings"}},
		setter: {[]string{"/admin/settings"}, []string{"/admin/article", "/admin/users"}},
		// A denial beats the role's *.
		denied: {[]string{"/admin/article", "/admin/footer", "/admin/users"}, []string{"/admin/blog_post", "/admin/settings"}},
	} {
		page := signedInBrowser(t, client, held).Get(adminRoot).AssertOK()
		for _, text := range want.present {
			if !strings.Contains(page.Body, text) {
				t.Errorf("%s is not offered %s", held.email, text)
			}
		}
		for _, text := range want.absent {
			if strings.Contains(page.Body, text) {
				t.Errorf("%s is offered %s", held.email, text)
			}
		}
	}
}

func TestAScreenTheAccountMayNotOpenIsTheNotFoundAlikeToTheByte(t *testing.T) {
	client, _ := frameClient(t)
	one := signedInBrowser(t, client, viewer)

	reference := one.Get(adminRoot + "/no-such-screen").AssertStatus(404)
	for _, path := range []string{"/no/such/screen", "/users/abc", "/settings", "/users", "/roles", "/logout", "/reset-password"} {
		if withoutToken(t, one.Get(adminRoot+path).AssertStatus(404)) != withoutToken(t, reference) {
			t.Errorf("GET %s differs from a path with nothing", path)
		}
	}
	token := formTokenOf(t, reference)
	for _, path := range []string{"/no/such/screen", "/settings"} {
		posted := one.Post(adminRoot+path, url.Values{"_token": {token}}).AssertStatus(404)
		if withoutToken(t, posted) != withoutToken(t, reference) {
			t.Errorf("POST %s differs from a path with nothing", path)
		}
		one.Post(adminRoot+path, url.Values{}).AssertStatus(419)
	}
	if !strings.Contains(reference.Body, "<title>Not found · Mainstay</title>") || strings.Contains(reference.Body, `<a href="/admin/settings"`) {
		t.Errorf("the not-found is not in the frame:\n%s", reference.Body)
	}
}

func TestTheSettingsScreenIsForWhoManagesSettingsAndSavesNothing(t *testing.T) {
	client, _ := frameClient(t)
	one := signedInBrowser(t, client, setter)

	page := one.Get(adminRoot + "/settings").AssertOK()
	for _, hook := range []string{`<title>General · Mainstay</title>`, `<nav aria-label="Settings"`, `action="/admin/settings" data-dirty-form`, `id="settings-form"`} {
		if !strings.Contains(page.Body, hook) {
			t.Errorf("the settings screen lacks %s", hook)
		}
	}
	submit(t, one, adminRoot+"/settings", adminRoot+"/settings", url.Values{"settings[nobody][key]": {"value"}}).AssertRedirect(adminRoot + "/settings")
	if followed := one.Get(adminRoot + "/settings").AssertOK(); !strings.Contains(followed.Body, `role="status"`) {
		t.Errorf("no status after saving:\n%s", followed.Body)
	}

	signedInBrowser(t, client, denied).Get(adminRoot + "/settings").AssertStatus(404)
}

func TestTheBuildIsServedUnchangedToAnyoneAndNothingElseIsReached(t *testing.T) {
	client, _ := frameClient(t)
	guest := browser(client)

	for _, file := range []string{"mainstay.css", "mainstay.js", "poppins-400-latin.woff2"} {
		want, err := os.ReadFile(distFolder + "/" + file)
		if err != nil {
			t.Fatal(err)
		}
		answer := guest.Get("/vendor/mainstay/" + file).AssertOK()
		if !bytes.Equal([]byte(answer.Body), want) {
			t.Errorf("%s is not served as it is", file)
		}
		if len(answer.Header["Set-Cookie"]) != 0 || answer.Header.Get("Cache-Control") != "no-cache" || answer.Header.Get("Etag") == "" {
			t.Errorf("%s: headers %v", file, answer.Header)
		}
		guest.WithHeader("If-None-Match", answer.Header.Get("Etag")).Get("/vendor/mainstay/" + file).AssertStatus(304)
	}
	for file, kind := range map[string]string{"mainstay.css": "text/css", "mainstay.js": "text/javascript", "poppins-400-latin.woff2": "font/woff2"} {
		if got := guest.Get("/vendor/mainstay/" + file).Header.Get("Content-Type"); !strings.HasPrefix(got, kind) {
			t.Errorf("%s is %s", file, got)
		}
	}

	for _, path := range []string{
		"/vendor/mainstay/..%2fgo.mod", "/vendor/mainstay/%2e%2e%2f%2e%2e%2fgo.mod", "/vendor/mainstay/%2e%2e", "/vendor/mainstay/mainstay.css%00",
		"/vendor/mainstay/.env", "/vendor/mainstay/", "/vendor/mainstay/mainstay.css/x", "/vendor/mainstay/..", "/vendor/mainstay/%00",
	} {
		if status := guest.Get(path).Status; status != 404 && status != 400 {
			t.Errorf("%s answered %d", path, status)
		}
	}
}

func accountPage(t *testing.T, one *laraveltest.Client) *webtest.Response {
	t.Helper()

	return one.Get(adminRoot + "/account").AssertOK()
}

func saveAccount(t *testing.T, one *laraveltest.Client, fields url.Values) {
	t.Helper()
	submit(t, one, adminRoot+"/account", adminRoot+"/account", fields).AssertRedirect(adminRoot + "/account")
}

func valueOf(t *testing.T, page *webtest.Response, name string) string {
	t.Helper()
	found := regexp.MustCompile(`<input id="[^"]*" name="` + name + `" type="[^"]*"(?: value="([^"]*)")?`).FindStringSubmatch(page.Body)
	if found == nil {
		t.Fatalf("no input %s:\n%s", name, page.Body)
	}

	return found[1]
}

func TestTheAccountPageShowsTheAccountAndNoPassword(t *testing.T) {
	client, _ := frameClient(t)
	page := accountPage(t, signedInBrowser(t, client, viewer))

	if valueOf(t, page, "name") != "Vic &lt;Viewer&gt; &amp; &#34;Co&#34;" || valueOf(t, page, "email") != viewer.email {
		t.Errorf("the values are not the account's, escaped:\n%s", page.Body)
	}
	for _, name := range []string{"password", "password_confirmation", "current_password"} {
		if valueOf(t, page, name) != "" {
			t.Errorf("%s is echoed", name)
		}
	}
	for _, hook := range []string{`maxlength="255"`, `<label for="settings-name"`, `<label for="settings-current"`, `Viewer`, `data-dirty-form`, `form="settings-form"`} {
		if !strings.Contains(page.Body, hook) {
			t.Errorf("the account page lacks %s", hook)
		}
	}
}

func TestAnAccountChangesItsNameAloneWithNoCurrentPassword(t *testing.T) {
	client, _ := frameClient(t)
	one := signedInBrowser(t, client, renamer)

	saveAccount(t, one, url.Values{"name": {"  Rena Renamed  "}, "email": {renamer.email}})

	page := accountPage(t, one)
	if valueOf(t, page, "name") != "Rena Renamed" || !strings.Contains(page.Body, `role="status"`) {
		t.Errorf("not saved:\n%s", page.Body)
	}
}

func TestARefusedChangeKeepsNothingAndShowsWhatWasSent(t *testing.T) {
	client, _ := frameClient(t)
	one := signedInBrowser(t, client, renamer)

	for name, fields := range map[string]url.Values{
		"a blank name":                {"name": {" \t "}, "email": {renamer.email}},
		"an over-long name":           {"name": {strings.Repeat("x", 256)}, "email": {renamer.email}},
		"another account's email":     {"name": {"Rena"}, "email": {strings.ToUpper(viewer.email)}, "current_password": {renamer.password}},
		"an email without a password": {"name": {"Rena"}, "email": {"other@example.test"}},
		"a wrong password":            {"name": {"Rena"}, "email": {"other@example.test"}, "current_password": {"wrong"}},
		"an unconfirmed password":     {"name": {"Rena"}, "email": {renamer.email}, "password": {"a long new password"}, "password_confirmation": {"another"}, "current_password": {renamer.password}},
		"a short password":            {"name": {"Rena"}, "email": {renamer.email}, "password": {"seven c"}, "password_confirmation": {"seven c"}, "current_password": {renamer.password}},
		"no address":                  {"name": {"Rena"}, "email": {"no address"}, "current_password": {renamer.password}},
		"a name with a NUL":           {"name": {"Re\x00na"}, "email": {renamer.email}},
	} {
		saveAccount(t, one, fields)

		refused := accountPage(t, one)
		if !strings.Contains(refused.Body, `role="alert"`) || strings.Contains(refused.Body, `role="status"`) {
			t.Errorf("%s: no error shown", name)
		}
		if valueOf(t, refused, "password") != "" || valueOf(t, refused, "current_password") != "" {
			t.Errorf("%s: a password is echoed", name)
		}
		if after := accountPage(t, one); valueOf(t, after, "name") != "Rena Renamer" || valueOf(t, after, "email") != renamer.email {
			t.Errorf("%s: something was kept", name)
		}
	}
	if signedInAs(t, browser(client).WithCookie(sessionKey, "")) != "" {
		t.Fatal("a guest was signed in")
	}
}

func TestANewEmailSignsInAndEndsALinkMailedBefore(t *testing.T) {
	client, fake := frameClient(t)
	one := signedInBrowser(t, client, renamer)
	askForLink(t, client, renamer.email)
	old := linkOf(t, mailsTo(fake, renamer.email)[0])

	saveAccount(t, one, url.Values{"name": {renamer.name}, "email": {"  Renamer-Moved@Example.TEST "}, "current_password": {renamer.password}})
	saveAccount(t, one, url.Values{"name": {renamer.name}, "email": {renamer.email}, "current_password": {renamer.password}})

	choose(t, browser(client), old, chosen(old.token, renamer.email, "chosen through an old link", "chosen through an old link")).AssertRedirect(old.path)
	if signIn(t, browser(client), renamer, renamer.password).Header.Get("Location") != adminRoot {
		t.Fatal("the password changed through a link mailed before the new email")
	}
}

func TestANewPasswordEndsEveryOtherSessionAndKeepsThisBrowserIn(t *testing.T) {
	client, _ := frameClient(t)
	here, other, remembered := browser(client), browser(client), browser(client)
	signIn(t, here, renamer, renamer.password, "remember", "1")
	signIn(t, other, renamer, renamer.password)
	rememberOnly := browser(client).WithCookie(rememberKey, signIn(t, remembered, renamer, renamer.password, "remember", "1").Cookie(rememberKey).Value)
	const fresh = "  a new password, spaces kept  "

	saveAccount(t, here, url.Values{"name": {renamer.name}, "email": {renamer.email}, "password": {fresh}, "password_confirmation": {fresh}, "current_password": {renamer.password}})

	if signedInAs(t, here) != renamer.email {
		t.Fatal("this browser was signed out")
	}
	if signedInAs(t, other) != "" || signedInAs(t, rememberOnly) != "" {
		t.Fatal("another session or remember cookie goes on")
	}
	if signIn(t, browser(client), renamer, fresh).Header.Get("Location") != adminRoot || signIn(t, browser(client), renamer, renamer.password).Header.Get("Location") == adminRoot {
		t.Fatal("the new password is not the one that signs in")
	}
}

func TestAPasswordLeftEmptyOrBlankIsKept(t *testing.T) {
	client, _ := frameClient(t)
	one := signedInBrowser(t, client, renamer)

	for _, blank := range [][2]string{{"", "anything"}, {"   ", "   "}} {
		saveAccount(t, one, url.Values{"name": {renamer.name}, "email": {renamer.email}, "password": {blank[0]}, "password_confirmation": {blank[1]}})
		if !strings.Contains(accountPage(t, one).Body, `role="status"`) {
			t.Errorf("%q was not accepted", blank)
		}
	}
	if signIn(t, browser(client), renamer, renamer.password).Header.Get("Location") != adminRoot {
		t.Fatal("the password changed")
	}
}

func TestFiveWrongCurrentPasswordsLockTheCheckAsAWrongOneAnswersAndNothingElse(t *testing.T) {
	client, _ := frameClient(t)
	one := signedInBrowser(t, client, guesser)
	moving := func(current string) url.Values {
		return url.Values{"name": {guesser.name}, "email": {"guesser-moved@example.test"}, "current_password": {current}}
	}

	for range 5 {
		saveAccount(t, one, moving("not it"))
	}
	wrong := withoutToken(t, accountPage(t, one))
	saveAccount(t, one, moving(guesser.password))
	if locked := withoutToken(t, accountPage(t, one)); locked != wrong {
		t.Errorf("a locked try shows more than a wrong one:\n%s\n%s", locked, wrong)
	}
	if valueOf(t, accountPage(t, one), "email") != guesser.email {
		t.Fatal("a locked try changed the email")
	}

	saveAccount(t, one, url.Values{"name": {"Gus Renamed"}, "email": {guesser.email}})
	if !strings.Contains(accountPage(t, one).Body, "Gus Renamed") {
		t.Error("the lock stops a change that needs no current password")
	}
	if signIn(t, browser(client), guesser, guesser.password).Header.Get("Location") != adminRoot {
		t.Error("the sign-in is locked with the account page")
	}

	neighbour := signedInBrowser(t, client, neighbor)
	saveAccount(t, neighbour, url.Values{"name": {neighbor.name}, "email": {"neighbor-moved@example.test"}, "current_password": {neighbor.password}})
	if valueOf(t, accountPage(t, neighbour), "email") != "neighbor-moved@example.test" {
		t.Error("another account is locked")
	}
}

func TestARightCurrentPasswordClearsTheCount(t *testing.T) {
	client, _ := frameClient(t)
	one := signedInBrowser(t, client, guesser)
	moving := func(current, target string) url.Values {
		return url.Values{"name": {guesser.name}, "email": {target}, "current_password": {current}}
	}

	for range 4 {
		saveAccount(t, one, moving("not it", "guesser-moved@example.test"))
	}
	saveAccount(t, one, moving(guesser.password, "guesser-moved@example.test"))
	for range 4 {
		saveAccount(t, one, moving("not it", guesser.email))
	}
	saveAccount(t, one, moving(guesser.password, guesser.email))

	if valueOf(t, accountPage(t, one), "email") != guesser.email {
		t.Fatal("the count was not cleared by a saved change")
	}
}

func TestAMethodNoScreenTakesIsTheNotFoundAsAPathWithNoScreenIs(t *testing.T) {
	client, _ := frameClient(t)
	one := signedInBrowser(t, client, viewer)

	reference := withoutToken(t, one.Get(adminRoot+"/no-such-screen").AssertStatus(404))
	token := formTokenOf(t, one.Get(adminRoot+"/no-such-screen"))
	form := url.Values{"_token": {token}}
	for _, path := range []string{"/settings", "/account", "/login", "/logout", "/forgot-password", "/reset-password", "/reset-password/abc", "/users/1/invite"} {
		for method, answered := range map[string]*webtest.Response{
			"PUT": one.Put(adminRoot+path, form), "PATCH": one.Patch(adminRoot+path, form), "DELETE": one.WithHeader("X-CSRF-TOKEN", token).Delete(adminRoot + path),
		} {
			if answered.Status != 404 || withoutToken(t, answered) != reference {
				t.Errorf("%s %s answers %d, not the not-found of a path with nothing", method, path, answered.Status)
			}
		}
	}
}

func TestAPathNoScreenAnswersIsTheNotFoundWithNoItemCurrentWhateverItsPath(t *testing.T) {
	client, _ := frameClient(t)
	one := signedInBrowser(t, client, denied)

	for _, path := range []string{"/media", "/article", "/showcase", "/no-such-screen"} {
		page := one.Get(adminRoot + path).AssertStatus(404)
		if strings.Count(page.Body, `aria-current="page"`) != 1 { // the trail's alone
			t.Errorf("%s marks an item of the navigation current:\n%s", path, page.Body)
		}
	}
}

func TestEachNavigationItemHasItsIconAndTheUserMenuTheInitialsOfTheName(t *testing.T) {
	client, _ := frameClient(t)
	page := signedInBrowser(t, client, denied).Get(adminRoot).AssertOK()

	items := strings.Count(page.Body, `text-ink flex flex-1 items-center gap-2">`)
	withIcon := strings.Count(page.Body, `text-ink flex flex-1 items-center gap-2"><span class="flex shrink-0" aria-hidden="true"><svg`)
	if items < 10 || withIcon != items {
		t.Errorf("%d of %d items have an icon", withIcon, items)
	}
	if !strings.Contains(page.Body, `text-accent-ink">DD</span>`) {
		t.Errorf("the user menu has no initials:\n%s", page.Body)
	}
}

func TestTheSignInPagesHaveAMainAndTheirFieldsAreRequired(t *testing.T) {
	client, _ := frameClient(t)

	for path, title := range map[string]string{
		"/login": "Sign in", "/forgot-password": "Forgot your password", "/reset-password/abc": "Choose a password",
	} {
		page := client.Get(adminRoot + path).AssertOK()
		if !strings.Contains(page.Body, "<title>"+title+" · Mainstay</title>") || !strings.Contains(page.Body, "<main>") || !strings.Contains(page.Body, "</main>") {
			t.Errorf("%s lacks its title or its main:\n%s", path, page.Body)
		}
		for _, input := range regexp.MustCompile(`<input type="(?:email|password)"[^>]*>`).FindAllString(page.Body, -1) {
			if !strings.Contains(input, " required") {
				t.Errorf("%s has an input that is not required: %s", path, input)
			}
		}
	}
}
