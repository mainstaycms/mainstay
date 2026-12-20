package feature_test

import (
	"crypto/sha512"
	"encoding/hex"
	"net/http"
	"net/url"
	"regexp"
	"strings"
	"testing"
	"time"

	"go.laravel.com/laraveltest"
	"go.laravel.com/mail"
	"go.laravel.com/mailtest"
	"go.laravel.com/webtest"
)

var linkPattern = regexp.MustCompile(`https?://[^\s<>"')\]]+`)

func askForLink(t *testing.T, client *laraveltest.Client, email string) *webtest.Response {
	t.Helper()

	return submit(t, browser(client), adminRoot+"/forgot-password", adminRoot+"/forgot-password", url.Values{"email": {email}})
}

type link struct{ token, email, path string }

func linkOf(t *testing.T, sent *mail.Email) link {
	t.Helper()
	for _, address := range linkPattern.FindAllString(sent.Text, -1) {
		parsed, err := url.Parse(address)
		if err != nil || parsed.Scheme+"://"+parsed.Host != appOrigin {
			t.Fatalf("an address outside the configured origin: %s", address)
		}
		if token, found := strings.CutPrefix(parsed.Path, adminRoot+"/reset-password/"); found {
			return link{token: token, email: parsed.Query().Get("email"), path: parsed.RequestURI()}
		}
	}
	t.Fatalf("no link in:\n%s", sent.Text)

	return link{}
}

func choose(t *testing.T, client *laraveltest.Client, got link, fields url.Values) *webtest.Response {
	t.Helper()

	return submit(t, client, got.path, adminRoot+"/reset-password", fields)
}

func chosen(token, email, password, confirmation string) url.Values {
	return url.Values{"token": {token}, "email": {email}, "password": {password}, "password_confirmation": {confirmation}}
}

func mailsTo(fake *mailtest.Fake, email string) []*mail.Email {
	var found []*mail.Email
	for _, sent := range fake.Emails() {
		if sent.To[0].Email == email {
			found = append(found, sent)
		}
	}

	return found
}

func TestAskingForALinkIsAnsweredAlikeAndOnlyAccountsAreMailed(t *testing.T) {
	client, fake := identityClient(t)

	var shown []string
	for _, email := range []string{sam.email, "nobody@example.test", invitee.email, strings.ToUpper(sam.email)} {
		guest := browser(client)
		submit(t, guest, adminRoot+"/forgot-password", adminRoot+"/forgot-password", url.Values{"email": {email}}).AssertRedirect(adminRoot + "/forgot-password")
		page := guest.Get(adminRoot + "/forgot-password").AssertOK()
		shown = append(shown, strings.NewReplacer(formTokenOf(t, page), "<token>", email, "<email>").Replace(page.Body))
	}
	for _, page := range shown[1:] {
		if page != shown[0] {
			t.Fatalf("two answers differ:\n%s\n----\n%s", shown[0], page)
		}
	}

	if len(mailsTo(fake, sam.email)) != 1 || len(mailsTo(fake, invitee.email)) != 1 || len(mailsTo(fake, "nobody@example.test")) != 0 {
		t.Fatalf("mailed %d emails", len(fake.Emails()))
	}
	sent := mailsTo(fake, sam.email)[0]
	if sent.Subject != "Reset your Mainstay password" || !strings.Contains(sent.Text, "60 minutes") || linkOf(t, sent).email != sam.email {
		t.Fatalf("%+v", sent)
	}
}

func TestAnInvalidEmailIsRefusedWithAMessageAndNothingMailed(t *testing.T) {
	client, fake := identityClient(t)
	for _, email := range []string{"", "nope", "a@b@c"} {
		askForLink(t, client, email).AssertRedirect(adminRoot + "/forgot-password")
	}
	fake.AssertNothingSent()
}

func TestALinkIsMailedAgainOnlyAfterAMinuteAndTheEarlierOneStaysGoodUntilThen(t *testing.T) {
	client, fake := identityClient(t)
	askForLink(t, client, sam.email)
	askForLink(t, client, sam.email)
	if len(mailsTo(fake, sam.email)) != 1 {
		t.Fatal("a second link was mailed within the minute")
	}
	first := linkOf(t, mailsTo(fake, sam.email)[0])

	client.Travel(61 * time.Second)
	askForLink(t, client, sam.email)
	if len(mailsTo(fake, sam.email)) != 2 {
		t.Fatal("no link after the minute")
	}
	second := linkOf(t, mailsTo(fake, sam.email)[1])

	choose(t, browser(client), first, chosen(first.token, sam.email, "a brand new fake password", "a brand new fake password")).AssertRedirectContains("reset-password")
	choose(t, browser(client), second, chosen(second.token, sam.email, "a brand new fake password", "a brand new fake password")).AssertRedirect(adminRoot + "/login")
}

func TestATokenIsStoredAsItsSHA384AndHoldsAtLeast128Bits(t *testing.T) {
	client, fake := identityClient(t)
	askForLink(t, client, sam.email)
	got := linkOf(t, mailsTo(fake, sam.email)[0])

	if !regexp.MustCompile(`^[A-Za-z0-9_-]{22,}$`).MatchString(got.token) {
		t.Fatalf("token %q", got.token)
	}
	sum := sha512.Sum384([]byte(got.token))
	client.AssertDatabaseHas("mainstay_password_resets", dbValues("user_id", sam.id, "token_hash", hex.EncodeToString(sum[:])))
	client.AssertDatabaseMissing("mainstay_password_resets", dbValues("token_hash", got.token))
}

func TestAPasswordIsChosenOnceThroughTheLinkAndEverySessionAndRememberCookieEnds(t *testing.T) {
	client, fake := identityClient(t)
	const fresh = "a brand new fake password"

	device := browser(client)
	signIn(t, device, sam, sam.password)
	remembered := browser(client)
	rememberedCookie := signIn(t, remembered, sam, sam.password, "remember", "1").Cookie(rememberKey).Value
	other := browser(client)
	signIn(t, other, manager, manager.password)

	askForLink(t, client, sam.email)
	got := linkOf(t, mailsTo(fake, sam.email)[0])
	guest := browser(client)
	guest.Get(got.path).AssertOK()

	for _, fields := range []url.Values{
		chosen(got.token, sam.email, fresh, fresh+"!"),
		chosen(got.token, sam.email, "short12", "short12"),
		chosen(got.token[:len(got.token)-1]+"A", sam.email, fresh, fresh),
		chosen(got.token, manager.email, fresh, fresh),
		chosen(got.token, "nobody@example.test", fresh, fresh),
		{"email": {sam.email}, "password": {fresh}, "password_confirmation": {fresh}},
		chosen(got.token, "", fresh, fresh),
	} {
		refused := choose(t, guest, got, fields)
		if refused.Status != http.StatusFound || strings.HasSuffix(refused.Header.Get("Location"), "/login") {
			t.Fatalf("%v: %d %s", fields, refused.Status, refused.Header.Get("Location"))
		}
	}
	signIn(t, browser(client), manager, manager.password).AssertRedirect(adminRoot)

	choose(t, guest, got, chosen(got.token, strings.ToUpper(sam.email), fresh, fresh)).AssertRedirect(adminRoot + "/login")
	if signedInAs(t, guest) != "" {
		t.Fatal("choosing a password signed the browser in")
	}

	signIn(t, browser(client), sam, sam.password).AssertRedirect(adminRoot + "/login")
	signIn(t, browser(client), sam, fresh).AssertRedirect(adminRoot)
	if signedInAs(t, device) != "" || signedInAs(t, remembered) != "" || signedInAs(t, browser(client).WithCookie(rememberKey, rememberedCookie)) != "" {
		t.Fatal("a session or remember cookie of the old password still signs in")
	}
	if signedInAs(t, other) != manager.email {
		t.Fatal("another account's session ended")
	}

	again := choose(t, browser(client), got, chosen(got.token, sam.email, "yet another fake password", "yet another fake password"))
	if strings.HasSuffix(again.Header.Get("Location"), "/login") {
		t.Fatal("a link was used twice")
	}
	signIn(t, browser(client), sam, "yet another fake password").AssertRedirect(adminRoot + "/login")
}

func TestARefusalNamingALinkWithAnotherEmailLeavesItGoodAndAnswersAlike(t *testing.T) {
	client, fake := identityClient(t)
	askForLink(t, client, sam.email)
	got := linkOf(t, mailsTo(fake, sam.email)[0])
	const fresh = "a brand new fake password"

	var locations []string
	for _, email := range []string{manager.email, "nobody@example.test", sam.email[:3]} {
		answer := choose(t, browser(client), got, chosen(got.token, email, fresh, fresh))
		locations = append(locations, strings.Replace(answer.Header.Get("Location"), url.QueryEscape(email), "<email>", 1))
	}
	if locations[0] != locations[1] {
		t.Fatalf("a wrong account and no account differ: %v", locations)
	}
	choose(t, browser(client), got, chosen(got.token, sam.email, fresh, fresh)).AssertRedirect(adminRoot + "/login")
}

func TestATokenThatIsNotTheOneMailedByteForByteIsRefusedAndTheLinkStaysGood(t *testing.T) {
	client, fake := identityClient(t)
	askForLink(t, client, sam.email)
	got := linkOf(t, mailsTo(fake, sam.email)[0])
	const fresh = "a brand new fake password"

	mistyped := map[string]string{
		"leading space":    " " + got.token,
		"trailing space":   got.token + " ",
		"tab":              got.token + "\t",
		"newline":          got.token + "\n",
		"NUL":              got.token + "\x00",
		"zero-width space": got.token + "\u200b",
		"uppercase":        strings.ToUpper(got.token),
	}
	for name, sent := range mistyped {
		answer := choose(t, browser(client), got, chosen(sent, sam.email, fresh, fresh))
		if strings.HasSuffix(answer.Header.Get("Location"), "/login") {
			t.Fatalf("%s: a token that is not the mailed one was taken", name)
		}
	}

	choose(t, browser(client), got, chosen(got.token, sam.email, fresh, fresh)).AssertRedirect(adminRoot + "/login")
	signIn(t, browser(client), sam, fresh).AssertRedirect(adminRoot)
}

func TestALinkExpiresAfterAnHour(t *testing.T) {
	client, fake := identityClient(t)
	askForLink(t, client, sam.email)
	got := linkOf(t, mailsTo(fake, sam.email)[0])
	const fresh = "a brand new fake password"

	client.Travel(59 * time.Minute)
	browser(client).Get(got.path).AssertOK()
	client.Travel(2 * time.Minute)
	answer := choose(t, browser(client), got, chosen(got.token, sam.email, fresh, fresh))
	if strings.HasSuffix(answer.Header.Get("Location"), "/login") {
		t.Fatal("an expired link was taken")
	}
	signIn(t, browser(client), sam, fresh).AssertRedirect(adminRoot + "/login")
}

func TestEveryByteOfAChosenPasswordCounts(t *testing.T) {
	client, fake := identityClient(t)
	shared := strings.Repeat("x", 72)
	askForLink(t, client, sam.email)
	got := linkOf(t, mailsTo(fake, sam.email)[0])

	choose(t, browser(client), got, chosen(got.token, sam.email, shared+"A", shared+"A")).AssertRedirect(adminRoot + "/login")

	signIn(t, browser(client), sam, shared+"B").AssertRedirect(adminRoot + "/login")
	signIn(t, browser(client), sam, shared).AssertRedirect(adminRoot + "/login")
	signIn(t, browser(client), sam, shared+"A").AssertRedirect(adminRoot)
}

func TestAPasswordKeepsItsSpacesAndIsStoredAsArgon2id(t *testing.T) {
	client, fake := identityClient(t)
	const spaced = "  fake test password spaced  "
	askForLink(t, client, sam.email)
	got := linkOf(t, mailsTo(fake, sam.email)[0])
	choose(t, browser(client), got, chosen(got.token, sam.email, spaced, spaced)).AssertRedirect(adminRoot + "/login")

	if stored := storedPassword(t, client, sam.id); !regexp.MustCompile(`^\$argon2id\$v=19\$m=47104,t=1,p=1\$[A-Za-z0-9+/]{22}\$[A-Za-z0-9+/]{43}$`).MatchString(stored) {
		t.Fatalf("stored as %s", stored)
	}
	signIn(t, browser(client), sam, strings.TrimSpace(spaced)).AssertRedirect(adminRoot + "/login")
	signIn(t, browser(client), sam, spaced).AssertRedirect(adminRoot)
}

func TestAnInvitedAccountChoosesItsFirstPasswordThroughAResetLink(t *testing.T) {
	client, fake := identityClient(t)
	askForLink(t, client, invitee.email)
	got := linkOf(t, mailsTo(fake, invitee.email)[0])
	const first = "an invited fake password"

	signIn(t, browser(client), invitee, first).AssertRedirect(adminRoot + "/login")
	choose(t, browser(client), got, chosen(got.token, invitee.email, first, first)).AssertRedirect(adminRoot + "/login")
	signIn(t, browser(client), invitee, first).AssertRedirect(adminRoot)
}

func TestAMailedLinkPointsAtTheConfiguredOriginWhateverHostWasAsked(t *testing.T) {
	client, fake := identityClient(t)
	guest := browser(client)
	token := formTokenOf(t, guest.Get(adminRoot+"/forgot-password").AssertOK())

	for _, host := range []string{"attacker.example", "attacker.example:8080", "cms.example.test.attacker.example"} {
		request, _ := http.NewRequest(http.MethodPost, adminRoot+"/forgot-password", strings.NewReader(url.Values{"_token": {token}, "email": {manager.email}}.Encode()))
		request.Host = host
		request.Header.Set("Content-Type", "application/x-www-form-urlencoded")
		request.Header.Set("X-Forwarded-Host", host)
		request.Header.Set("X-Forwarded-Proto", "http")
		guest.Do(request)
		client.Travel(61 * time.Second)
	}

	sent := mailsTo(fake, manager.email)
	if len(sent) == 0 {
		t.Fatal("nothing was mailed")
	}
	for _, each := range sent {
		linkOf(t, each)
		if strings.Contains(each.Text, "attacker") {
			t.Fatalf("the mail names the host asked:\n%s", each.Text)
		}
	}
}

func TestAMailThatCannotBeSentIsNotToldApartFromOneThatWas(t *testing.T) {
	client := identityClientWithoutMailFake(t)
	known := askForLink(t, client, sam.email)
	unknown := askForLink(t, client, "nobody@example.test")

	known.AssertRedirect(adminRoot + "/forgot-password")
	unknown.AssertRedirect(adminRoot + "/forgot-password")
	if known.Status != unknown.Status {
		t.Fatal("the answers differ")
	}
}
