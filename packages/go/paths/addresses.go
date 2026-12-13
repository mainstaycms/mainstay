// Package paths is the paths entries answer to: what may not be one, and the
// table that keeps each to one entry per locale. A type's route, and the path it
// builds, are content's.
package paths

import (
	"fmt"
	"slices"
	"strings"

	"mainstay/content"
)

// Addresses is where paths are served and what else answers there.
type Addresses struct {
	// Prefixes is the base of each content locale, "" for the root.
	Prefixes map[string]string
	// Under are the prefixes the app answers everything beneath, At the single
	// paths of its other GET routes.
	Under, At []string
}

// Shadows says a request for a locale's path would be answered by something else:
// a route of the app's, or another locale whose prefix it runs into.
func (a Addresses) Shadows(locale, path string) bool {
	full := a.Prefixes[locale] + path
	if path == "/" && a.Prefixes[locale] != "" {
		full = a.Prefixes[locale]
	}
	if slices.Contains(a.At, full) || slices.ContainsFunc(a.Under, func(prefix string) bool { return under(full, prefix) }) {
		return true
	}

	return a.localeOf(full) != locale
}

// localeOf is the locale of the longest prefix the full path lies under.
func (a Addresses) localeOf(full string) string {
	found := ""
	longest := -1
	for locale, prefix := range a.Prefixes {
		if len(prefix) > longest && under(full, prefix) {
			found, longest = locale, len(prefix)
		}
	}

	return found
}

// under compares whole segments: /nlx is not under /nl.
func under(path, prefix string) bool {
	return prefix == "" || path == prefix || strings.HasPrefix(path, prefix+"/")
}

// Check refuses a site whose routes could not be served: a locale without a
// prefix of its own, a route that does not name exactly the content locales, or
// a pattern whose every path something else answers.
func Check(types content.Types, locales content.Locales, addresses Addresses) error {
	prefixes := map[string]bool{}
	for _, locale := range locales {
		prefix, served := addresses.Prefixes[locale]
		if !served || prefixes[prefix] {
			return fmt.Errorf("paths: locale %q needs a prefix of its own", locale)
		}
		prefixes[prefix] = true
	}
	if len(addresses.Prefixes) != len(locales) {
		return fmt.Errorf("paths: there are prefixes for locales the site does not have")
	}

	for _, declared := range types {
		if declared.Route.IsZero() {
			continue
		}
		for _, locale := range locales {
			pattern := declared.Route.Pattern(locale)
			if pattern == "" || declared.Route.ByLocale != nil && len(declared.Route.ByLocale) != len(locales) {
				return fmt.Errorf("paths: the route of %s needs a pattern for each content locale and no other", declared.Handle)
			}
			// A placeholder is no prefix or route segment, so only what
			// answers every value answers the pattern.
			if addresses.Shadows(locale, pattern) {
				return fmt.Errorf("paths: every %s path of %q, the route of %s, is answered by something else", locale, pattern, declared.Handle)
			}
		}
	}

	return nil
}
