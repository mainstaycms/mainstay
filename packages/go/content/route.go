package content

import (
	"encoding/json"
	"errors"
	"fmt"
	"regexp"
	"slices"
	"strings"
)

// Route is the pattern the paths of a type's entries are built from: one for
// every content locale, or one for each. A pattern is "/", or segments that are
// each a lowercase slug or one {field}. The zero Route gives no paths.
type Route struct {
	Every    string
	ByLocale map[string]string
}

const slug = `[a-z0-9]+(?:-[a-z0-9]+)*`

// MaxPathLength is the most characters a path holds.
const MaxPathLength = 255

var (
	slugPattern        = regexp.MustCompile(`^` + slug + `$`)
	pathPattern        = regexp.MustCompile(`^(?:/|(?:/` + slug + `)+)$`)
	routePattern       = regexp.MustCompile(`^(?:/|(?:/(?:` + slug + `|\{[a-z][A-Za-z0-9]*\}))+)$`)
	placeholderPattern = regexp.MustCompile(`\{([^}]*)\}`)
)

// IsPath says an entry could answer to the path.
func IsPath(path string) bool {
	return len(path) <= MaxPathLength && pathPattern.MatchString(path)
}

func (r Route) IsZero() bool {
	return r.Every == "" && r.ByLocale == nil
}

// Pattern is the pattern of a locale, empty where the route has none for it.
func (r Route) Pattern(locale string) string {
	if r.ByLocale != nil {
		return r.ByLocale[locale]
	}

	return r.Every
}

func (r Route) patterns() []string {
	if r.ByLocale == nil {
		return []string{r.Every}
	}
	var patterns []string
	for _, pattern := range r.ByLocale {
		patterns = append(patterns, pattern)
	}

	return patterns
}

// Placeholders is the fields a path is built from, in any locale's pattern.
func (r Route) Placeholders() []string {
	var names []string
	for _, pattern := range r.patterns() {
		for _, found := range placeholderPattern.FindAllStringSubmatch(pattern, -1) {
			names = append(names, found[1])
		}
	}
	slices.Sort(names)

	return slices.Compact(names)
}

// PlaceholdersOf is the fields the path of one locale is built from.
func (r Route) PlaceholdersOf(locale string) []string {
	return Route{Every: r.Pattern(locale)}.Placeholders()
}

// Path is the path of a locale built from an entry's values, and false where the
// locale has no pattern or a value is no path segment.
func (r Route) Path(locale string, values map[string]any) (string, bool) {
	built := true
	path := placeholderPattern.ReplaceAllStringFunc(r.Pattern(locale), func(placeholder string) string {
		value, _ := values[strings.Trim(placeholder, "{}")].(string)
		built = built && slugPattern.MatchString(value)

		return value
	})

	return path, built && path != ""
}

// UnmarshalJSON reads a route as a seed file writes it: one pattern, or one per
// locale.
func (r *Route) UnmarshalJSON(data []byte) error {
	if err := json.Unmarshal(data, &r.Every); err == nil {
		return nil
	}

	return json.Unmarshal(data, &r.ByLocale)
}

// validateRoute refuses a route no path could be built from. Which locales it
// has to name, and what else answers its paths, only the site knows.
func (t Type) validateRoute() error {
	switch {
	case t.Route.IsZero():
		return nil
	case t.IsGlobal():
		return errors.New("a global has no route")
	case t.Route.Every != "" && t.Route.ByLocale != nil:
		return errors.New("a route is one pattern or one per locale, not both")
	}
	for _, pattern := range t.Route.patterns() {
		if !routePattern.MatchString(pattern) {
			return fmt.Errorf("route pattern %q is not / or segments that are each a lowercase slug or one {field}", pattern)
		}
	}
	for _, name := range t.Route.Placeholders() {
		if err := t.validatePlaceholder(name); err != nil {
			return fmt.Errorf("the route names {%s}, %w", name, err)
		}
	}

	return nil
}

func (t Type) validatePlaceholder(name string) error {
	field, found := t.Field(name)
	switch {
	case !found:
		return errors.New("which is no field of the type")
	case !slices.Contains([]FieldType{Text, Textarea, Select}, field.Type):
		return errors.New("which holds no string")
	case !field.Required:
		return errors.New("which is optional, and a path cannot be built from nothing")
	case field.Internal:
		return errors.New("which is internal, and a path is published")
	case slices.ContainsFunc(field.Options, func(option string) bool { return !slugPattern.MatchString(option) }):
		return errors.New("which offers an option that is no path segment")
	}

	return nil
}
