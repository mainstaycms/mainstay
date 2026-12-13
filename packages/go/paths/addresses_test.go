package paths_test

import (
	"testing"

	"mainstay/content"
	"mainstay/paths"
)

var (
	locales   = content.NewLocales("en", "nl")
	addresses = paths.Addresses{
		Prefixes: map[string]string{"en": "", "nl": "/nl"},
		Under:    []string{"/api/mainstay"},
		At:       []string{"/up"},
	}
)

func TestShadowsWhatSomethingElseAnswers(t *testing.T) {
	for _, one := range []struct {
		locale, path string
		shadowed     bool
	}{
		{"en", "/nl", true}, {"en", "/nl/x", true}, {"en", "/nlx", false}, {"en", "/up", true}, {"en", "/up/x", false},
		{"en", "/api/mainstay", true}, {"en", "/api/mainstay/x", true}, {"en", "/api/mainstayx", false},
		{"en", "/", false}, {"nl", "/", false}, {"nl", "/up", false}, {"nl", "/api/mainstay", false},
	} {
		if got := addresses.Shadows(one.locale, one.path); got != one.shadowed {
			t.Errorf("%s %s: got %v", one.locale, one.path, got)
		}
	}
}

func TestCheckRefusesRoutesTheSiteCannotServe(t *testing.T) {
	routed := func(route content.Route) content.Types {
		return content.Types{{Handle: "page", Route: route}}
	}

	if err := paths.Check(routed(content.Route{Every: "/{title}"}), locales, addresses); err != nil {
		t.Error(err)
	}
	for _, route := range []content.Route{
		{ByLocale: map[string]string{"en": "/a"}},
		{ByLocale: map[string]string{"en": "/a", "nl": "/b", "de": "/c"}},
		{Every: "/api/mainstay/{title}"},
		{ByLocale: map[string]string{"en": "/nl/{title}", "nl": "/{title}"}},
	} {
		if err := paths.Check(routed(route), locales, addresses); err == nil {
			t.Errorf("%+v was taken", route)
		}
	}
}
