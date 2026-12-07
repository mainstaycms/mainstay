// Package content is Mainstay's content model: how types are declared, how their
// entries are validated, listed, sorted and described. It does no I/O.
package content

import (
	"fmt"
	"regexp"
	"slices"
	"strings"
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
)

const TitleField = "title"

var fieldTypes = []FieldType{Text, Textarea, Integer, Number, Boolean, Date, Moment, Select}

type Field struct {
	Name     string    `json:"name"`
	Type     FieldType `json:"type"`
	Required bool      `json:"required"`
	Options  []string  `json:"options,omitempty"`
}

type Type struct {
	Handle string  `json:"handle"`
	Label  string  `json:"label"`
	Fields []Field `json:"fields"`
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
		"parent_id", "owner_id", "published_by", "template", "missing", "title", "content",
	}
)

// FieldsWithTitle is the declared fields behind the implicit required title.
func (t Type) FieldsWithTitle() []Field {
	return append([]Field{{Name: TitleField, Type: Text, Required: true}}, t.Fields...)
}

func (t Type) Field(name string) (Field, bool) {
	for _, field := range t.FieldsWithTitle() {
		if field.Name == name {
			return field, true
		}
	}

	return Field{}, false
}

// Validate refuses a declaration that no app could store or describe.
func (t Type) Validate() error {
	if err := validateHandle(t.Handle); err != nil {
		return err
	}
	if strings.TrimSpace(t.Label) == "" {
		return fmt.Errorf("type %s has no label", t.Handle)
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

	return nil
}

// IsHandle says whether a string has the shape of a type handle.
func IsHandle(candidate string) bool {
	return handlePattern.MatchString(candidate)
}

func validateHandle(handle string) error {
	switch {
	case !IsHandle(handle):
		return fmt.Errorf("type handle %q is not lower snake_case", handle)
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
	case slices.Contains(reservedNames, snakeCase(field.Name)):
		return fmt.Errorf("%s is a reserved name", where)
	case !slices.Contains(fieldTypes, field.Type):
		return fmt.Errorf("%s has unknown type %q", where, field.Type)
	case field.Type == Select && len(field.Options) == 0:
		return fmt.Errorf("%s is a select without options", where)
	case field.Type != Select && len(field.Options) > 0:
		return fmt.Errorf("%s has options but is not a select", where)
	}

	return nil
}

func snakeCase(name string) string {
	return strings.ToLower(capitals.ReplaceAllStringFunc(name, func(capital string) string { return "_" + capital }))
}
