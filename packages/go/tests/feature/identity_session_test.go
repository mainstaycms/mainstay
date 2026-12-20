package feature_test

import (
	"net/http"
	"net/url"
	"strings"
	"testing"
)

func setCookies(header http.Header) map[string]string {
	cookies := map[string]string{}
	for _, line := range header.Values("Set-Cookie") {
		name, _, _ := strings.Cut(line, "=")
		cookies[name] = line
	}

	return cookies
}

func TestTheSessionCookieIsTheOnlyOneAnAnswerSetsAndIsHeldAsTheContractSays(t *testing.T) {
	client, _ := identityClient(t)
	guest := browser(client)

	form := guest.Get(adminRoot + "/login").AssertOK()
	if cookies := setCookies(form.Header); len(cookies) != 1 || cookies[sessionKey] == "" {
		t.Fatalf("cookies %v", cookies)
	}
	answer := signIn(t, guest, sam, sam.password)
	cookie := setCookies(answer.Header)[sessionKey]
	for _, want := range []string{"Max-Age=7200", "HttpOnly", "SameSite=Lax", "Path=/"} {
		if !strings.Contains(cookie, want) {
			t.Errorf("%s lacks %s", cookie, want)
		}
	}
	if len(setCookies(answer.Header)) != 1 {
		t.Errorf("cookies %v", setCookies(answer.Header))
	}
	root := guest.Get(adminRoot).AssertOK()
	if !strings.Contains(setCookies(root.Header)[sessionKey], "Max-Age=7200") || len(setCookies(root.Header)) != 1 {
		t.Errorf("the root renews the session: %v", setCookies(root.Header))
	}
}

func TestASessionIsNewOnceTheAccountSignsInAndEndsWithSigningOut(t *testing.T) {
	client, _ := identityClient(t)
	guest := browser(client)
	asGuest := guest.Get(adminRoot + "/login").AssertOK().Cookie(sessionKey).Value

	answer := signIn(t, guest, sam, sam.password).AssertRedirect(adminRoot)
	signedIn := answer.Cookie(sessionKey).Value
	if signedIn == asGuest {
		t.Fatal("the session kept its identifier")
	}
	if signedInAs(t, browser(client).WithCookie(sessionKey, asGuest)) != "" {
		t.Fatal("the guest's cookie signs in")
	}
	if signedInAs(t, browser(client).WithCookie(sessionKey, signedIn)) != sam.email {
		t.Fatal("the cookie of the sign-in does not")
	}

	submit(t, guest, adminRoot, adminRoot+"/logout", url.Values{}).AssertRedirect(adminRoot + "/login")
	if signedInAs(t, guest) != "" || signedInAs(t, browser(client).WithCookie(sessionKey, signedIn)) != "" {
		t.Fatal("signed out and still signed in")
	}
}

func TestSigningOutOfOneSessionLeavesAnotherOfTheAccount(t *testing.T) {
	client, _ := identityClient(t)
	one, two := browser(client), browser(client)
	signIn(t, one, sam, sam.password)
	signIn(t, two, sam, sam.password)

	submit(t, one, adminRoot, adminRoot+"/logout", url.Values{}).AssertRedirect(adminRoot + "/login")

	if signedInAs(t, two) != sam.email {
		t.Fatal("the other session ended")
	}
}

func TestASignOutOfAGuestIsTheSameAnswer(t *testing.T) {
	client, _ := identityClient(t)
	submit(t, browser(client), adminRoot+"/login", adminRoot+"/logout", url.Values{}).AssertRedirect(adminRoot + "/login")
}

const rememberKey = "remember_web"

func TestRememberedAccountsComeBackWithTheSessionGoneAndOnlyThen(t *testing.T) {
	client, _ := identityClient(t)

	answer := signIn(t, browser(client), sam, sam.password, "remember", "1")
	cookies := setCookies(answer.Header)
	if len(cookies) != 2 {
		t.Fatalf("cookies %v", cookies)
	}
	for _, want := range []string{"Max-Age=34560000", "HttpOnly", "SameSite=Lax", "Path=/"} {
		if !strings.Contains(cookies[rememberKey], want) {
			t.Errorf("%s lacks %s", cookies[rememberKey], want)
		}
	}
	if signedInAs(t, browser(client).WithCookie(rememberKey, answer.Cookie(rememberKey).Value)) != sam.email {
		t.Fatal("the remember cookie did not sign in")
	}

	if cookies := setCookies(signIn(t, browser(client), manager, manager.password).Header); len(cookies) != 1 {
		t.Fatalf("an ordinary sign-in set %v", cookies)
	}
}

func TestSigningOutForgetsTheRememberCookie(t *testing.T) {
	client, _ := identityClient(t)
	device := browser(client)
	remembered := signIn(t, device, sam, sam.password, "remember", "1").Cookie(rememberKey).Value

	submit(t, device, adminRoot, adminRoot+"/logout", url.Values{}).AssertRedirect(adminRoot + "/login")

	if signedInAs(t, browser(client).WithCookie(rememberKey, remembered)) != "" {
		t.Fatal("a forgotten remember cookie signs in")
	}
}

func TestEveryPostNeedsTheFormTokenOrASameOriginBrowser(t *testing.T) {
	client, _ := identityClient(t)
	fields := url.Values{"email": {sam.email}, "password": {sam.password}}

	guest := browser(client)
	guest.Get(adminRoot + "/login").AssertOK()
	guest.Post(adminRoot+"/login", fields).AssertStatus(419)
	fields.Set("_token", "not the token")
	guest.Post(adminRoot+"/login", fields).AssertStatus(419)
	fields.Del("_token")
	guest.WithHeader("Sec-Fetch-Site", "cross-site").Post(adminRoot+"/login", fields).AssertStatus(419)
	guest.WithHeader("Sec-Fetch-Site", "same-site").Post(adminRoot+"/login", fields).AssertStatus(419)
	guest.WithHeader("Sec-Fetch-Site", "none").Post(adminRoot+"/login", fields).AssertStatus(419)
	if signedInAs(t, guest) != "" {
		t.Fatal("a request without a token signed in")
	}

	// A guest's POST to a path with nothing there is a 419 before the guard.
	guest.Post(adminRoot+"/nothing", url.Values{}).AssertStatus(419)

	guest.WithHeader("Sec-Fetch-Site", "same-origin").Post(adminRoot+"/login", fields).AssertRedirectContains(adminRoot)
}

func TestTheFormTokenMayBeTheHeaderAndIsItsSessionsOwn(t *testing.T) {
	client, _ := identityClient(t)
	fields := url.Values{"email": {sam.email}, "password": {sam.password}}

	other := browser(client)
	foreign := formTokenOf(t, other.Get(adminRoot+"/login").AssertOK())
	guest := browser(client)
	token := formTokenOf(t, guest.Get(adminRoot+"/login").AssertOK())

	guest.WithHeader("X-CSRF-TOKEN", foreign).Post(adminRoot+"/login", fields).AssertStatus(419)
	guest.WithHeader("X-CSRF-TOKEN", token).Post(adminRoot+"/login", fields).AssertRedirect(adminRoot)
}

func TestTheFormTokenChangesWithSigningInAndOut(t *testing.T) {
	client, _ := identityClient(t)
	guest := browser(client)
	asGuest := formTokenOf(t, guest.Get(adminRoot+"/login").AssertOK())
	guest.Post(adminRoot+"/login", url.Values{"_token": {asGuest}, "email": {sam.email}, "password": {sam.password}}).AssertRedirect(adminRoot)
	guest.Post(adminRoot+"/logout", url.Values{"_token": {asGuest}}).AssertStatus(419)

	signedIn := formTokenOf(t, guest.Get(adminRoot).AssertOK())
	if signedIn == asGuest {
		t.Fatal("the token did not change on signing in")
	}
	guest.Post(adminRoot+"/logout", url.Values{"_token": {signedIn}}).AssertRedirect(adminRoot + "/login")
	guest.Post(adminRoot+"/login", url.Values{"_token": {signedIn}, "email": {sam.email}, "password": {sam.password}}).AssertStatus(419)
}

func TestThePageNamesTheAccountEscapedAndHasASignOutForm(t *testing.T) {
	client, _ := identityClient(t)
	if _, err := dbExec(client, "update mainstay_users set name = ? where id = ?", `<b>"Sam" & co</b>`, sam.id); err != nil {
		t.Fatal(err)
	}
	guest := browser(client)
	signIn(t, guest, sam, sam.password)

	page := guest.Get(adminRoot).AssertOK()
	if strings.Contains(page.Body, "<b>") || !strings.Contains(page.Body, "&lt;b&gt;&#34;Sam&#34; &amp; co&lt;/b&gt;") {
		t.Fatalf("the name is not escaped:\n%s", page.Body)
	}
	if !strings.Contains(page.Body, `action="/admin/logout"`) || !strings.Contains(page.Body, `<meta name="csrf-token" content="`+formTokenOf(t, page)+`">`) {
		t.Fatalf("no sign-out form or token:\n%s", page.Body)
	}
	page.AssertHeader("Cache-Control", "no-store").AssertHeader("Referrer-Policy", "no-referrer")
}
