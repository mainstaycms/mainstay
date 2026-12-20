package identity

import (
	"strings"
	"testing"
)

func TestALinkIsAtTheConfiguredOriginWithTheEmailEncoded(t *testing.T) {
	got := Link("https://cms.example.test/", "/admin", "tok-en_1", "a+b@example.test")
	want := "https://cms.example.test/admin/reset-password/tok-en_1?email=a%2Bb%40example.test"
	if got != want {
		t.Fatalf("got %s, want %s", got, want)
	}
}

func TestTheMailsSayWhatTheContractAsksOf(t *testing.T) {
	reset := ResetMessage("https://x.test/l")
	invitation := InvitationMessage("https://x.test/l", "Mona Manager")

	if reset.Subject != "Reset your Mainstay password" || !strings.Contains(reset.Text, "https://x.test/l") || !strings.Contains(reset.Text, "60 minutes") {
		t.Errorf("reset: %+v", reset)
	}
	if invitation.Subject != "Your Mainstay account" || !strings.Contains(invitation.Text, "Mona Manager") || !strings.Contains(invitation.Text, "60 minutes") {
		t.Errorf("invitation: %+v", invitation)
	}
}

func TestEmailsAreNormalizedAndChecked(t *testing.T) {
	if NormalizedEmail(" \u00a0A@Example.TEST\t") != "a@example.test" {
		t.Error("not trimmed and lowered")
	}
	for email, want := range map[string]bool{"a@example.test": true, "": false, "a": false, "A <a@example.test>": false, "a@example.test, b@example.test": false, strings.Repeat("a", 250) + "@example.test": false,
		"a@-b.co": false, "a@b-.co": false, "a@b_c.co": false, "a@b#c.co": false, "a@" + strings.Repeat("b", 64) + ".co": false, "a@b.co\n": false, "ü@b.co": false, "a@ü.co": false, "a..b@c.de": false, "o'brien@b.co": true} {
		if IsEmail(email) != want {
			t.Errorf("%q: %v", email, !want)
		}
	}
}

func TestAnEmailIsTrimmedAsLaravelTrimsAndLoweredInAscii(t *testing.T) {
	for typed, want := range map[string]string{
		"\u200bA@B.CO\u200e": "a@b.co",
		"\ufeffa@b.co\u0000": "a@b.co",
		"\u3000a@b.co\u2003": "a@b.co",
		"SESS\u0130ON@b.co":  "sess\u0130on@b.co",
		"sessi\u212An@b.co":  "sessi\u212an@b.co",
		"\u00e9@B.CO":        "\u00e9@b.co",
	} {
		if got := NormalizedEmail(typed); got != want {
			t.Errorf("%q: %q, not %q", typed, got, want)
		}
		if IsEmail(NormalizedEmail(typed)) && strings.ContainsAny(typed, "\u0130\u212a\u00e9") {
			t.Errorf("%q became an address", typed)
		}
	}
}
