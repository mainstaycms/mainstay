package content

import (
	"bytes"
	"encoding/json"
	"encoding/json/jsontext"
	"errors"
	"fmt"
	"math"
	"slices"
	"strconv"
	"strings"
	"time"
	"unicode"
	"unicode/utf8"

	"go.laravel.com/date"
)

const (
	MaxTextLength = 255
	momentLayout  = "2006-01-02T15:04:05Z"
)

var jsonNull = []byte("null")

// DecodeValues checks JSON fields against either the localized or the shared
// fields of a type (no other field, every required one set, each of its field's
// type) and returns them as the values that are stored.
func (t Type) DecodeValues(raw map[string]json.RawMessage, localized bool) (map[string]any, error) {
	for name := range raw {
		field, declared := t.Field(name)
		if !declared {
			return nil, fmt.Errorf("type %s has no field %s", t.Handle, name)
		}
		if field.Localized != localized {
			return nil, fmt.Errorf("type %s field %s: localized is %t", t.Handle, name, field.Localized)
		}
	}

	values := map[string]any{}
	for _, field := range t.AllFields() {
		if field.Localized != localized {
			continue
		}
		value, err := field.decode(raw[field.Name])
		if err != nil {
			return nil, fmt.Errorf("type %s field %s: %w", t.Handle, field.Name, err)
		}
		values[field.Name] = value
	}

	return values, nil
}

func (f Field) decode(raw json.RawMessage) (any, error) {
	// A seed names a target or an item as a write does, and a left out list is
	// empty.
	if f.HoldsRefs() || f.IsMedia() {
		return f.created(jsontext.Value(raw))
	}
	// A seed's blocks are stored as given, those no write takes included, as a
	// fixture has to hold what a read is to leave out.
	if f.HoldsBlocks() && jsontext.Value(raw).Kind() == jsontext.KindBeginObject && jsontext.Value(raw).IsValid() {
		return jsontext.Value(raw).Clone(), nil
	}
	// So is a rich text value that is no document at all, which a read answers
	// as null; a document is held to the schema.
	if f.Type == RichText && !f.HoldsBlocks() && len(raw) > 0 && !bytes.Equal(raw, jsonNull) && !isStoredDocument(jsontext.Value(raw)) {
		return jsontext.Value(raw).Clone(), nil
	}
	if len(raw) == 0 || bytes.Equal(raw, jsonNull) {
		if f.Required {
			return nil, errors.New("is required")
		}

		return nil, nil
	}

	switch f.Type {
	case RichText:
		return f.document(jsontext.Value(raw))
	case Text, Textarea:
		return f.decodeText(raw)
	case Select:
		return f.decodeOption(raw)
	case Integer:
		return strconv.ParseInt(string(raw), 10, 64)
	case Number:
		return decodeFinite(raw)
	case Boolean:
		return decodeBoolean(raw)
	case Date:
		return decodeDate(raw)
	case Moment:
		return decodeMoment(raw)
	}

	return nil, fmt.Errorf("has unknown type %q", f.Type)
}

func (f Field) decodeText(raw json.RawMessage) (string, error) {
	text, err := decodeString(raw)
	if err != nil {
		return "", err
	}
	if f.Type == Text && utf8.RuneCountInString(text) > f.maxLength() {
		return "", fmt.Errorf("is longer than %d characters", f.maxLength())
	}
	if !f.Required && isBlank(text) {
		return "", errors.New("is blank, which reads as null")
	}

	return text, nil
}

func (f Field) decodeOption(raw json.RawMessage) (string, error) {
	option, err := decodeString(raw)
	if err != nil {
		return "", err
	}
	if !slices.Contains(f.Options, option) {
		return "", fmt.Errorf("%q is not one of %v", option, f.Options)
	}

	return option, nil
}

func decodeFinite(raw json.RawMessage) (float64, error) {
	number, err := strconv.ParseFloat(string(raw), 64)
	if err != nil {
		return 0, err
	}
	if math.IsInf(number, 0) || math.IsNaN(number) {
		return 0, errors.New("is not finite")
	}

	return number, nil
}

func decodeBoolean(raw json.RawMessage) (bool, error) {
	if string(raw) != "true" && string(raw) != "false" {
		return false, errors.New("is not true or false")
	}

	return string(raw) == "true", nil
}

func decodeDate(raw json.RawMessage) (date.Date, error) {
	text, err := decodeString(raw)
	if err != nil {
		return date.Date{}, err
	}

	return date.Parse(text)
}

func decodeMoment(raw json.RawMessage) (time.Time, error) {
	text, err := decodeString(raw)
	if err != nil {
		return time.Time{}, err
	}
	moment, err := time.Parse(momentLayout, text)
	if err != nil {
		return time.Time{}, err
	}
	// time.Parse tolerates fractional seconds the layout leaves out...
	if moment.Format(momentLayout) != text {
		return time.Time{}, fmt.Errorf("%q is not in the form %s", text, momentLayout)
	}

	return moment, nil
}

func decodeString(raw json.RawMessage) (string, error) {
	var text string
	if err := json.Unmarshal(raw, &text); err != nil {
		return "", errors.New("is not a string")
	}
	if strings.ContainsRune(text, 0) {
		return "", errors.New("holds a NUL byte, which PostgreSQL cannot store")
	}

	return text, nil
}

// Trimmed strips whitespace and NUL from both ends, as the contract strips input.
func Trimmed(text string) string {
	return strings.TrimFunc(text, func(character rune) bool { return unicode.IsSpace(character) || character == 0 })
}

func isBlank(text string) bool {
	return len(bytes.TrimSpace([]byte(text))) == 0
}
