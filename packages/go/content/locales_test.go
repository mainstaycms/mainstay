package content

import "testing"

func TestResolveGivesOnlyTheSitesLocales(t *testing.T) {
	locales := NewLocales("en", "nl")

	for raw, want := range map[string]string{"": "en", " ": "en", "en": "en", "nl": "nl", "\u00a0nl\u2003": "nl", "nl\n": "nl", "\x00nl\x00": "nl", "\x00": "en"} {
		if got, err := locales.Resolve(raw); err != nil || got != want {
			t.Errorf("%q: got %q, %v, want %q", raw, got, err, want)
		}
	}
	for _, raw := range []string{"de", "NL", "Nl", "nl-NL", "en_US", "en,nl", "*", "0", "null", "n\x00l", "\xff"} {
		if got, err := locales.Resolve(raw); err == nil {
			t.Errorf("%q: got %q, want an error", raw, got)
		}
	}
}

func TestNewLocalesPanicsOnWhatNoRequestCouldName(t *testing.T) {
	for name, locales := range map[string][]string{"empty": {""}, "padded": {"en "}, "twice": {"en", "en"}} {
		t.Run(name, func(t *testing.T) {
			defer func() {
				if recover() == nil {
					t.Error("want a panic")
				}
			}()
			NewLocales(locales[0], locales[1:]...)
		})
	}
}
