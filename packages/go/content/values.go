package content

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"math"
	"slices"
	"strconv"
	"time"
	"unicode/utf8"
)

const (
	MaxTextLength = 255
	dateLayout    = "2006-01-02"
	momentLayout  = "2006-01-02T15:04:05Z"
)

// Values holds an entry's fields as the exact JSON they were given in.
type Values map[string]json.RawMessage

var jsonNull = []byte("null")

// ValidateValues checks an entry's fields against its type: no unknown field,
// every required one set, each of its field's type.
func (t Type) ValidateValues(values Values) error {
	for name := range values {
		if _, declared := t.Field(name); !declared {
			return fmt.Errorf("type %s has no field %s", t.Handle, name)
		}
	}

	for _, field := range t.FieldsWithTitle() {
		if err := field.validateValue(values[field.Name]); err != nil {
			return fmt.Errorf("type %s field %s: %w", t.Handle, field.Name, err)
		}
	}

	return nil
}

func (f Field) validateValue(raw json.RawMessage) error {
	if len(raw) == 0 || bytes.Equal(raw, jsonNull) {
		if f.Required {
			return errors.New("is required")
		}

		return nil
	}

	switch f.Type {
	case Text, Textarea:
		return f.validateString(raw)
	case Select:
		return f.validateOption(raw)
	case Integer:
		_, err := strconv.ParseInt(string(raw), 10, 64)

		return err
	case Number:
		return validateFinite(raw)
	case Boolean:
		return validateBoolean(raw)
	case Date:
		return validateTime(raw, dateLayout)
	case Moment:
		return validateTime(raw, momentLayout)
	}

	return fmt.Errorf("has unknown type %q", f.Type)
}

func (f Field) validateString(raw json.RawMessage) error {
	text, err := decodeString(raw)
	if err != nil {
		return err
	}
	if f.Type == Text && utf8.RuneCountInString(text) > MaxTextLength {
		return fmt.Errorf("is longer than %d characters", MaxTextLength)
	}
	if !f.Required && isBlank(text) {
		return errors.New("is blank, which reads as null")
	}

	return nil
}

func (f Field) validateOption(raw json.RawMessage) error {
	option, err := decodeString(raw)
	if err != nil {
		return err
	}
	if !slices.Contains(f.Options, option) {
		return fmt.Errorf("%q is not one of %v", option, f.Options)
	}

	return nil
}

func validateFinite(raw json.RawMessage) error {
	number, err := strconv.ParseFloat(string(raw), 64)
	if err != nil {
		return err
	}
	if math.IsInf(number, 0) || math.IsNaN(number) {
		return errors.New("is not finite")
	}

	return nil
}

func validateBoolean(raw json.RawMessage) error {
	if string(raw) != "true" && string(raw) != "false" {
		return errors.New("is not true or false")
	}

	return nil
}

func validateTime(raw json.RawMessage, layout string) error {
	text, err := decodeString(raw)
	if err != nil {
		return err
	}
	parsed, err := time.Parse(layout, text)
	if err != nil {
		return err
	}
	// time.Parse tolerates fractional seconds the layout leaves out...
	if parsed.Format(layout) != text {
		return fmt.Errorf("%q is not in the form %s", text, layout)
	}

	return nil
}

func decodeString(raw json.RawMessage) (string, error) {
	var text string
	if err := json.Unmarshal(raw, &text); err != nil {
		return "", errors.New("is not a string")
	}

	return text, nil
}

func isBlank(text string) bool {
	return len(bytes.TrimSpace([]byte(text))) == 0
}
