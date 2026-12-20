package feature_test

import (
	"net/url"
	"strings"
	"testing"
)

func TestAnEmailIsTrimmedOfWhatLaravelTrimsAndNothingLoweredOutsideAsciiIsAnAddress(t *testing.T) {
	client, _ := identityClient(t)

	for _, typed := range []string{"\u200b" + sam.email + "\u200e", "\ufeff" + sam.email, sam.email + "\x00", "\u3000" + strings.ToUpper(sam.email) + "\u2003"} {
		guest := browser(client)
		signIn(t, guest, account{email: typed}, sam.password).AssertRedirect(adminRoot)
		if signedInAs(t, guest) != sam.email {
			t.Errorf("%q did not sign in", typed)
		}
	}
	// U+0130 and the Kelvin sign lower to ASCII letters in some languages' tables.
	for _, typed := range []string{"SAM@EXAMPLE.TEST"[:1] + "\u0130" + "M@example.test", "sam@example.tes\u212a"} {
		guest := browser(client)
		signIn(t, guest, account{email: typed}, sam.password).AssertRedirect(adminRoot + "/login")
		if signedInAs(t, guest) != "" {
			t.Errorf("%q signed in", typed)
		}
	}
}

func TestAPasswordOfNothingButWhatTrimTakesOffIsBlankWhereverItIsGivenAndNeverCounted(t *testing.T) {
	client, _ := identityClient(t)

	for _, blank := range []string{"", " ", "\t\n", "\x00", "        "} {
		signIn(t, browser(client), sam, blank).AssertRedirect(adminRoot + "/login")
	}
	// None of them counted as a failure, so a sixth try with the right password still signs in.
	signIn(t, browser(client), sam, sam.password).AssertRedirect(adminRoot)

	// A non-breaking space is not trimmed, so it is a wrong password, and counts.
	for range 5 {
		signIn(t, browser(client), account{email: "nobody@example.test"}, "\u00a0").AssertRedirect(adminRoot + "/login")
	}
	locked := browser(client)
	signIn(t, locked, account{email: "nobody@example.test"}, "x").AssertRedirect(adminRoot + "/login")
	if !strings.Contains(locked.Get(adminRoot+"/login").AssertOK().Body, "Try again in a minute") {
		t.Fatal("five wrong tries of U+00A0 did not lock")
	}
}

func TestABlankNewPasswordIsRefusedAsTooShortAndTheLinkStaysGood(t *testing.T) {
	client, fake := identityClient(t)
	askForLink(t, client, sam.email)
	got := linkOf(t, mailsTo(fake, sam.email)[0])

	answer := choose(t, browser(client), got, chosen(got.token, sam.email, "        ", "        "))
	answer.AssertRedirect(adminRoot + "/reset-password/" + got.token + "?email=" + url.QueryEscape(sam.email))
	signIn(t, browser(client), sam, sam.password).AssertRedirect(adminRoot)
}

func TestARefusedChoiceGoesBackToTheFormOfTheTokenSentWithTheEmailTrimmedAsTyped(t *testing.T) {
	client, fake := identityClient(t)
	askForLink(t, client, sam.email)
	got := linkOf(t, mailsTo(fake, sam.email)[0])
	typed := "  " + strings.ToUpper(sam.email) + " "

	choose(t, browser(client), got, chosen(got.token, typed, "short", "short")).
		AssertRedirect(adminRoot + "/reset-password/" + got.token + "?email=" + url.QueryEscape(strings.TrimSpace(typed)))
	choose(t, browser(client), got, chosen("", typed, "a long enough one", "a long enough one")).
		AssertRedirect(adminRoot + "/forgot-password")
}

func TestARefusedInvitationGoesToTheAdminAndNotToTheInvitedAccountsPage(t *testing.T) {
	client, fake := identityClient(t)

	submit(t, signedInBrowser(t, client, manager), adminRoot, adminRoot+"/users/1001/invite", url.Values{}).
		AssertRedirect(adminRoot)
	fake.AssertNothingSent()
}

func TestABodyThatCannotBeReadCarriesNoTokenAndIsA419(t *testing.T) {
	client, _ := identityClient(t)
	guest := browser(client)
	guest.Get(adminRoot + "/login").AssertOK()

	for _, body := range []string{"%%%%&&&&====", "_token=x;email=a;password=b", "email=%ZZ&password=%"} {
		guest.PostBody(adminRoot+"/login", "application/x-www-form-urlencoded", []byte(body)).AssertStatus(419)
	}
}

func TestAPathThatTakesOnlyAPostIsAnyOtherPathToAGuestAndNotFoundToAnAccount(t *testing.T) {
	client, _ := identityClient(t)
	guest := browser(client)
	signedUp := signedInBrowser(t, client, manager)

	for _, path := range []string{"/logout", "/reset-password", "/reset-password/", "/users/1004/invite"} {
		guest.Get(adminRoot + path).AssertRedirect(adminRoot + "/login")
	}
	for _, path := range []string{"/logout", "/reset-password", "/users/1004/invite"} {
		signedUp.Get(adminRoot + path).AssertStatus(404)
	}
}

func TestABodyOverALimitIsA413WithOrWithoutAToken(t *testing.T) {
	client, _ := identityClient(t)
	big := url.Values{"email": {sam.email}, "password": {strings.Repeat("x", 2<<20)}}

	browser(client).PostBody(adminRoot+"/login", "application/x-www-form-urlencoded", []byte(big.Encode())).AssertStatus(413)
}
