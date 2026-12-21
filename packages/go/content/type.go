// Package content is Mainstay's content model: how types are declared, how their
// entries are validated, listed, filtered, sorted and described. It does no I/O.
package content

import (
	"errors"
	"fmt"
	"math"
	"regexp"
	"slices"
	"strings"
	"unicode/utf8"
)

type FieldType string

const (
	Text     FieldType = "text"
	Textarea FieldType = "textarea"
	Integer  FieldType = "integer"
	Number   FieldType = "number"
	Boolean  FieldType = "boolean"
	Date     FieldType = "date"
	Moment   FieldType = "moment"
	Select   FieldType = "select"
	// Relation points at entries, by Ref.
	Relation FieldType = "relation"
	// Terms holds a list of one taxonomy's terms: a list relation to it that
	// where asks which entries hold a term.
	Terms FieldType = "terms"
	// RichText holds a Document, kept as JSON and neither filtered nor sorted on.
	RichText FieldType = "richText"
	// Image and File hold one item of the media library, by its id.
	Image FieldType = "image"
	File  FieldType = "file"
)

// The implicit fields of an entry type.
const (
	TitleField   = "title"
	ContentField = "content"
)

var fieldTypes = []FieldType{Text, Textarea, Integer, Number, Boolean, Date, Moment, Select, Relation, Terms, RichText, Image, File}

type Field struct {
	Name     string    `json:"name"`
	Type     FieldType `json:"type"`
	Required bool      `json:"required"`
	Options  []string  `json:"options,omitempty"`
	// Localized keeps the value per locale, in the type's locales table.
	Localized bool `json:"localized,omitempty"`
	// Internal is seen only by who may edit the type.
	Internal bool `json:"internal,omitempty"`
	// Min and Max are inclusive bounds on an integer or number. On text, Max is
	// the most characters it holds.
	Min *float64 `json:"min,omitempty"`
	Max *float64 `json:"max,omitempty"`
	// Default is stored where a create leaves the field out: a string, a float64
	// or a bool, as a seed file decodes one.
	Default any `json:"default,omitempty"`
	// To is the entry types a relation points at, and Many has it hold a list.
	To   []string `json:"to,omitempty"`
	Many bool     `json:"many,omitempty"`
	// Of is the taxonomy of a terms field.
	Of string `json:"of,omitempty"`
	// Sizes are those an image is shown at, by name: a width, or a width and a
	// height to cut to. Accept is the extensions a file takes, nil for all.
	Sizes  map[string][]int `json:"sizes,omitempty"`
	Accept []string         `json:"accept,omitempty"`
	// listed is the blocks a content takes at its top level, out of registry.
	listed   []string
	registry Blocks
	// inPath marks a field the type's route builds a path from, which takes a
	// path segment only.
	inPath bool
}

// Shape says whether a type holds many entries or one record. The zero shape is
// an entry type.
type Shape string

const (
	// Global is a type with one record, such as a site's footer. It has no title
	// and no plural: its capabilities are named by its handle.
	Global Shape = "global"
	// Taxonomy is an entry type whose entries are terms, which only manage writes.
	Taxonomy Shape = "taxonomy"
)

type Type struct {
	Handle string `json:"handle"`
	Label  string `json:"label"`
	Shape  Shape  `json:"shape,omitempty"`
	// Plural is the noun of an entry type's capabilities, as in edit_<plural>.
	Plural string `json:"plural"`
	// Public lets a caller without a token read the type.
	Public bool    `json:"public"`
	Fields []Field `json:"fields"`
	// Blocks are those its content takes at its top level, by handle.
	Blocks []string `json:"blocks,omitempty"`
	// registry is every block of the site, which WithBlocks gives.
	registry Blocks
	// Route gives each entry a path per locale.
	Route Route `json:"route,omitzero"`
	// Heading is where the admin lists a type edited as a page, "" for any other.
	Heading string `json:"-"`
}

const (
	// PostgreSQL cuts names at 63 bytes, and the longest built from a handle
	// adds 15, as in <handle>_locales_unique...
	maxHandleLength = 48
	maxColumnLength = 63
)

// Types is every content type of a site, in declaration order.
type Types []Type

// NewTypes collects declarations, and panics where two share a handle or a
// capability name.
func NewTypes(declared ...Type) Types {
	for index, candidate := range declared {
		if _, repeated := Types(declared[:index]).Find(candidate.Handle); repeated {
			panic(fmt.Sprintf("content: type %s is declared twice", candidate.Handle))
		}
		if err := candidate.validateTargets(declared); err != nil {
			panic("content: " + err.Error())
		}
	}

	named := map[string]bool{}
	for _, name := range Types(declared).Capabilities() {
		if named[name] {
			panic(fmt.Sprintf("content: two things derive the capability %s, so give a type another plural", name))
		}
		named[name] = true
	}

	return declared
}

func (types Types) Find(handle string) (Type, bool) {
	for _, declared := range types {
		if declared.Handle == handle {
			return declared, true
		}
	}

	return Type{}, false
}

var (
	handlePattern = regexp.MustCompile(`^[a-z][a-z0-9_]*$`)
	namePattern   = regexp.MustCompile(`^[a-z][A-Za-z0-9]*$`)
	capitals      = regexp.MustCompile(`[A-Z]`)
)

// Names the content tables, the payload or the PHP package already use.
var (
	reservedHandles = []string{
		"sites", "uris", "migrations", "agent_conversations", "agent_conversation_messages",
		"media", "login", "logout", "users", "roles", "account", "dashboard", "settings",
	}
	reservedNames = []string{
		"id", "type", "locale", "uri", "created_at", "updated_at", "deleted_at", "site_id",
		"parent_id", "owner_id", "published_by", "template", "missing", TitleField, ContentField,
	}
)

// Table holds one row per entry, with the values every locale shares.
func (t Type) Table() string {
	return t.Handle
}

// LocalesTable holds one row per entry and locale.
func (t Type) LocalesTable() string {
	return t.Handle + "_locales"
}

// TableOf is the table that keeps a field's column.
func (t Type) TableOf(field Field) string {
	if field.Localized {
		return t.LocalesTable()
	}

	return t.Table()
}

// Column is the field's column name.
func (f Field) Column() string {
	return snakeCase(f.Name)
}

func (t Type) IsGlobal() bool {
	return t.Shape == Global
}

func (t Type) IsTaxonomy() bool {
	return t.Shape == Taxonomy
}

// AllFields is the declared fields, behind the implicit required title and
// optional content of an entry type.
func (t Type) AllFields() []Field {
	if t.IsGlobal() {
		return t.Fields
	}

	implicit := []Field{
		{Name: TitleField, Type: Text, Required: true, Localized: true},
		{Name: ContentField, Type: RichText, Localized: true, listed: t.Blocks, registry: t.registry},
	}

	fields := append(implicit, t.Fields...)
	for _, name := range t.Route.Placeholders() {
		for index := range fields {
			fields[index].inPath = fields[index].inPath || fields[index].Name == name
		}
	}

	return fields
}

func (t Type) Field(name string) (Field, bool) {
	for _, field := range t.AllFields() {
		if field.Name == name {
			return field, true
		}
	}

	return Field{}, false
}

// WithoutInternalFields is the type as one who may not edit it knows it.
func (t Type) WithoutInternalFields() Type {
	t.Fields = slices.DeleteFunc(slices.Clone(t.Fields), func(field Field) bool { return field.Internal })

	return t
}

// Validate refuses a declaration that no app could store or describe.
func (t Type) Validate() error {
	if err := validateHandle(t.Handle); err != nil {
		return err
	}
	if strings.TrimSpace(t.Label) == "" {
		return fmt.Errorf("type %s has no label", t.Handle)
	}

	if err := t.validatePlural(); err != nil {
		return err
	}

	seen := map[string]bool{}
	for _, field := range t.Fields {
		if err := validateField(t.Handle, field); err != nil {
			return err
		}
		if seen[field.Name] {
			return fmt.Errorf("type %s declares field %s twice", t.Handle, field.Name)
		}
		seen[field.Name] = true
	}
	if err := t.validateRoute(); err != nil {
		return fmt.Errorf("type %s: %w", t.Handle, err)
	}

	return nil
}

func (t Type) validatePlural() error {
	switch {
	case t.IsGlobal() && t.Plural != "":
		return fmt.Errorf("global %s has a plural, but its capabilities are named by its handle", t.Handle)
	case t.Shape != "" && !t.IsGlobal() && !t.IsTaxonomy():
		return fmt.Errorf("type %s has unknown shape %q", t.Handle, t.Shape)
	case !t.IsGlobal() && !handlePattern.MatchString(t.Plural):
		return fmt.Errorf("type %s has no lower snake_case plural", t.Handle)
	}

	return nil
}

func validateHandle(handle string) error {
	switch {
	case !handlePattern.MatchString(handle):
		return fmt.Errorf("type handle %q is not lower snake_case", handle)
	case len(handle) > maxHandleLength:
		return fmt.Errorf("type handle %q is longer than %d characters", handle, maxHandleLength)
	case slices.Contains(reservedHandles, handle),
		strings.HasPrefix(handle, "mainstay_"),
		strings.HasSuffix(handle, "_locales"),
		strings.HasSuffix(handle, "_entries"):
		return fmt.Errorf("type handle %q is reserved", handle)
	}

	return nil
}

func validateField(handle string, field Field) error {
	where := fmt.Sprintf("type %s field %q", handle, field.Name)

	switch {
	case !namePattern.MatchString(field.Name):
		return fmt.Errorf("%s is not camelCase", where)
	case slices.Contains(reservedNames, field.Column()):
		return fmt.Errorf("%s is a reserved name", where)
	case len(field.Column()) > maxColumnLength:
		return fmt.Errorf("%s is longer than a column name may be", where)
	}

	return validateShape(where, field)
}

// validateShape holds a field, of a type or of a block, to what its type takes.
func validateShape(where string, field Field) error {
	switch {
	case slices.ContainsFunc(field.Options, func(option string) bool { return utf8.RuneCountInString(option) > MaxTextLength }):
		return fmt.Errorf("%s has an option longer than %d characters", where, MaxTextLength)
	case !slices.Contains(fieldTypes, field.Type):
		return fmt.Errorf("%s has unknown type %q", where, field.Type)
	case field.Type == Select && len(field.Options) == 0:
		return fmt.Errorf("%s is a select without options", where)
	case field.Type != Select && len(field.Options) > 0:
		return fmt.Errorf("%s has options but is not a select", where)
	}

	if err := validateRelation(field); err != nil {
		return fmt.Errorf("%s %w", where, err)
	}
	if err := validateMedia(field); err != nil {
		return fmt.Errorf("%s %w", where, err)
	}
	if err := validateBounds(field); err != nil {
		return fmt.Errorf("%s %w", where, err)
	}
	if field.Default != nil {
		if value, err := field.defaultValue(); err != nil || value == nil {
			return fmt.Errorf("%s has a default %v it does not take", where, field.Default)
		}
	}

	return nil
}

func validateBounds(field Field) error {
	isNumeric := field.Type == Integer || field.Type == Number
	if field.Min != nil && !isNumeric {
		return errors.New("has a min but is no integer or number")
	}
	if field.Max != nil && !isNumeric && field.Type != Text {
		return errors.New("has a max but is no text, integer or number")
	}
	for _, bound := range []*float64{field.Min, field.Max} {
		if bound == nil {
			continue
		}
		if math.IsInf(*bound, 0) || math.IsNaN(*bound) || (field.Type != Number && *bound != math.Trunc(*bound)) {
			return fmt.Errorf("has a bound %v that is not a finite number of its type", *bound)
		}
	}
	if field.Type == Text && field.Max != nil && (*field.Max < 1 || *field.Max > MaxTextLength) {
		return fmt.Errorf("has a max that is not from 1 to %d", MaxTextLength)
	}
	if field.Min != nil && field.Max != nil && *field.Min > *field.Max {
		return errors.New("has a min above its max")
	}

	return nil
}

// maxLength is the most characters a text field holds.
func (f Field) maxLength() int {
	if f.Max != nil {
		return int(*f.Max)
	}

	return MaxTextLength
}

func snakeCase(name string) string {
	return strings.ToLower(capitals.ReplaceAllStringFunc(name, func(capital string) string { return "_" + capital }))
}
