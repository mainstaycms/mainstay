package content

import (
	"fmt"
	"slices"
	"strings"
)

// Locales is the content locales of a site, the default one first.
type Locales []string

// NewLocales panics on a locale no request could ask for, or a repeated one.
func NewLocales(fallback string, others ...string) Locales {
	locales := append(Locales{fallback}, others...)
	for index, locale := range locales {
		if locale == "" || locale != strings.TrimSpace(locale) || slices.Contains(locales[:index], locale) {
			panic(fmt.Sprintf("content: locale %q is empty, padded or declared twice", locale))
		}
	}

	return locales
}

// Resolve turns the raw locale query value into one of the site's locales, so
// nothing else reaches the database. A blank value is the default locale, and
// the ends are stripped as a body's are, NUL included.
func (l Locales) Resolve(raw string) (string, error) {
	locale := trimmed(raw)
	if locale == "" {
		return l[0], nil
	}
	if !slices.Contains(l, locale) {
		return "", fmt.Errorf("there is no locale %q", locale)
	}

	return locale, nil
}
