package feature_test

import (
	"net/url"
	"strings"
	"testing"
	"time"
)

func TestAGuestIsSentToTheLoginPageFromEveryPathUnderTheAdmin(t *testing.T) {
	client, _ := identityClient(t)
	guest := browser(client)

	for _, path := range []string{"", "/", "/nothing-here", "/account", "/users/1", "/users/1/invite?x=1", "/a/b/c"} {
		guest.Get(adminRoot + path).AssertRedirect(adminRoot + "/login")
	}
	form := guest.Get(adminRoot + "/login").AssertOK().AssertHeaderPresent("Content-Type")
	if !strings.HasPrefix(form.Header.Get("Content-Type"), "text/html") {
		t.Fatalf("the form is %s", form.Header.Get("Content-Type"))
	}
	formTokenOf(t, form)
}

func TestSigningInNamesTheAccountAndReturnsToWhatAGuestAsked(t *testing.T) {
	client, _ := identityClient(t)
	guest := browser(client)

	guest.Get(adminRoot + "/nothing-here?tab=2").AssertRedirect(adminRoot + "/login")
	signIn(t, guest, sam, sam.password).AssertRedirect(adminRoot + "/nothing-here?tab=2")
	if signedInAs(t, guest) != sam.email {
		t.Fatal("not signed in as sam")
	}
	guest.Get(adminRoot + "/login").AssertRedirectContains(adminRoot)

	other := browser(client)
	signIn(t, other, sam, sam.password).AssertRedirect(adminRoot)
}

func TestASignInNeverSendsTheBrowserOutsideTheAdmin(t *testing.T) {
	client, _ := identityClient(t)

	for _, asked := range []string{"//evil.example/x", "/admin//evil.example/x", "/administrator", "/admin.evil", "/%2f%2fevil.example"} {
		guest := browser(client)
		guest.Get(asked)
		answer := signIn(t, guest, sam, sam.password)
		location := answer.Header.Get("Location")
		if location != adminRoot {
			t.Errorf("asking for %q sent the browser to %q", asked, location)
		}
	}
}

func TestTheEmailIsTrimmedAndAnyCaseAndThePasswordIsExact(t *testing.T) {
	client, _ := identityClient(t)

	guest := browser(client)
	signIn(t, guest, account{email: "  " + strings.ToUpper(sam.email) + " "}, sam.password).AssertRedirect(adminRoot)
	if signedInAs(t, guest) != sam.email {
		t.Fatal("not signed in")
	}

	for _, password := range []string{sam.password + " ", " " + sam.password, strings.ToUpper(sam.password), sam.password[:len(sam.password)-1]} {
		other := browser(client)
		signIn(t, other, sam, password).AssertRedirect(adminRoot + "/login")
		if signedInAs(t, other) != "" {
			t.Fatalf("signed in with %q", password)
		}
	}
}

func TestAWrongPasswordAnUnknownEmailAndNoPasswordAreOneAnswerToTheByte(t *testing.T) {
	client, _ := identityClient(t)
	tries := []struct{ email, typed string }{
		{sam.email, "not the password"}, {strings.ToUpper(sam.email), "not the password"},
		{"nobody@example.test", "not the password"}, {invitee.email, "not the password"}, {invitee.email, ""},
	}

	var shown []string
	for _, try := range tries {
		guest := browser(client)
		answer := submit(t, guest, adminRoot+"/login", adminRoot+"/login", url.Values{"email": {try.email}, "password": {try.typed}})
		if try.typed == "" {
			answer.AssertRedirect(adminRoot + "/login")
			continue
		}
		answer.AssertRedirect(adminRoot + "/login")
		page := guest.Get(adminRoot + "/login").AssertOK()
		shown = append(shown, strings.NewReplacer(formTokenOf(t, page), "<token>", try.email, "<email>").Replace(page.Body))
		if signedInAs(t, guest) != "" {
			t.Fatal("signed in")
		}
	}
	for _, page := range shown[1:] {
		if page != shown[0] {
			t.Fatalf("two refusals differ:\n%s\n----\n%s", shown[0], page)
		}
	}
}

func TestAMissingOrMalformedFieldIsRefusedWithAMessageAndNothingCounted(t *testing.T) {
	client, _ := identityClient(t)

	for _, fields := range []url.Values{
		{"password": {sam.password}}, {"email": {sam.email}}, {"email": {""}, "password": {sam.password}}, {"email": {sam.email}, "password": {"   "}},
		{"email": {"not an address"}, "password": {"x"}}, {"email[]": {sam.email}, "password": {sam.password}}, {"email": {strings.Repeat("a", 300) + "@example.test"}, "password": {"x"}},
	} {
		guest := browser(client)
		submit(t, guest, adminRoot+"/login", adminRoot+"/login", fields).AssertRedirect(adminRoot + "/login")
		if signedInAs(t, guest) != "" {
			t.Fatalf("signed in with %v", fields)
		}
	}
	// Ten refusals above made no failure that counts.
	signIn(t, browser(client), sam, sam.password).AssertRedirect(adminRoot)
}

func TestFiveFailuresLockAnEmailForAMinuteWhateverItsCaseSpacingOrForwardedAddress(t *testing.T) {
	client, _ := identityClient(t)
	typings := []string{sam.email, strings.ToUpper(sam.email), " " + sam.email, sam.email + "\t", sam.email}

	for i, typed := range typings {
		forwarded := browser(client).WithHeader("X-Forwarded-For", "203.0.113."+string(rune('1'+i)))
		signIn(t, forwarded, account{email: typed}, "not the password").AssertRedirect(adminRoot + "/login")
	}

	locked := browser(client).WithHeader("X-Forwarded-For", "198.51.100.9")
	signIn(t, locked, sam, sam.password).AssertRedirect(adminRoot + "/login")
	if signedInAs(t, locked) != "" {
		t.Fatal("signed in while locked")
	}
	signIn(t, browser(client), manager, manager.password).AssertRedirect(adminRoot)
	signIn(t, browser(client).WithIP("192.0.2.77"), sam, sam.password).AssertRedirect(adminRoot)

	client.Travel(61 * time.Second)
	signIn(t, browser(client), sam, sam.password).AssertRedirect(adminRoot)
}

func TestAnEmailNoAccountHasIsCountedAndLockedAlike(t *testing.T) {
	client, _ := identityClient(t)
	for range 5 {
		signIn(t, browser(client), account{email: "nobody@example.test"}, "x").AssertRedirect(adminRoot + "/login")
	}
	locked := browser(client)
	signIn(t, locked, account{email: "nobody@example.test"}, "x").AssertRedirect(adminRoot + "/login")
	page := locked.Get(adminRoot + "/login").AssertOK()
	if !strings.Contains(page.Body, "Try again in a minute") {
		t.Fatalf("the lock was not told:\n%s", page.Body)
	}
}

func TestASuccessClearsTheCount(t *testing.T) {
	client, _ := identityClient(t)
	for range 4 {
		signIn(t, browser(client), sam, "not the password")
	}
	signIn(t, browser(client), sam, sam.password).AssertRedirect(adminRoot)
	for range 4 {
		signIn(t, browser(client), sam, "not the password")
	}
	signIn(t, browser(client), sam, sam.password).AssertRedirect(adminRoot)
}

func TestAPasswordTheOldParametersMadeSignsInOnceAndIsKeptAtTheContractsFromThen(t *testing.T) {
	client, _ := identityClient(t)
	const older = "$argon2id$v=19$m=8192,t=2,p=1$c29tZXNhbHRzb21lc2FsdA$"
	hashed := olderHash(t, "fake test password older", older)
	client.AssertDatabaseCount("mainstay_users", 5)
	if _, err := dbExec(client, "update mainstay_users set password = ? where id = ?", hashed, sam.id); err != nil {
		t.Fatal(err)
	}

	signIn(t, browser(client), sam, "fake test password older").AssertRedirect(adminRoot)

	stored := storedPassword(t, client, sam.id)
	if !strings.HasPrefix(stored, "$argon2id$v=19$m=47104,t=1,p=1$") || stored == hashed {
		t.Fatalf("kept as %s", stored)
	}
	signIn(t, browser(client), sam, "fake test password older").AssertRedirect(adminRoot)
}

func TestNothingButArgon2idSignsIn(t *testing.T) {
	client, _ := identityClient(t)
	bcrypted := "$2y$04$abcdefghijklmnopqrstuuAa1Dz2HA9VXuUDX2G0J0c0cNpkW9D0u"
	for _, stored := range []string{bcrypted, "plain", "$argon2i$v=19$m=47104,t=1,p=1$c29tZXNhbHRzb21lc2FsdA$" + strings.Repeat("A", 43)} {
		if _, err := dbExec(client, "update mainstay_users set password = ? where id = ?", stored, sam.id); err != nil {
			t.Fatal(err)
		}
		guest := browser(client)
		signIn(t, guest, sam, "plain").AssertRedirect(adminRoot + "/login")
		if signedInAs(t, guest) != "" {
			t.Fatalf("signed in on %q", stored)
		}
		client = client.NewBrowser()
	}
}
