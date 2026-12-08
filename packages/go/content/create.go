package content

import (
	"encoding/json/jsontext"
	"encoding/json/v2"
	"errors"
	"fmt"
	"maps"
	"math"
	"slices"
	"strings"
	"time"
	"unicode/utf8"

	"go.laravel.com/date"
)

// MaxCreateBytes is the longest body a create takes.
const MaxCreateBytes = 1 << 20

// Create is an entry to be written in one locale: Values holds every field of
// the type by name, as it is stored.
type Create struct {
	Locale string
	Values map[string]any
}

// FieldErrors is what is wrong with each field at fault.
type FieldErrors map[string][]string

func (FieldErrors) Error() string {
	return "The given data was invalid."
}

// ParseCreate reads the body of a create. Faults in values come back together as
// FieldErrors; any other error is about the body, its locale or its keys.
func (t Type) ParseCreate(body []byte, locales Locales) (Create, error) {
	// The decoder refuses invalid UTF-8, a lone surrogate and a repeated name.
	var request struct {
		Data   jsontext.Value `json:"data"`
		Locale jsontext.Value `json:"locale"`
	}
	if err := json.Unmarshal(body, &request); err != nil {
		return Create{}, errors.New("the body must be a JSON object, with no name twice")
	}
	if request.Data.Kind() != jsontext.KindBeginObject {
		return Create{}, errors.New("data must be an object of fields")
	}
	var data map[string]jsontext.Value
	if err := json.Unmarshal(request.Data, &data); err != nil {
		return Create{}, fmt.Errorf("reading data: %w", err)
	}

	locale, err := locales.fromBody(request.Locale)
	if err != nil {
		return Create{}, err
	}
	values, err := t.createdValues(data)
	if err != nil {
		return Create{}, err
	}

	return Create{Locale: locale, Values: values}, nil
}

// fromBody is the locale a create names, absent and null being the default.
func (l Locales) fromBody(raw jsontext.Value) (string, error) {
	switch raw.Kind() {
	case jsontext.KindInvalid, jsontext.KindNull:
		return l[0], nil
	case jsontext.KindString:
		name, err := unquote(raw)
		if err != nil {
			return "", err
		}

		return l.Resolve(trimmed(name))
	}

	return "", errors.New("locale must be a string")
}

func (t Type) createdValues(data map[string]jsontext.Value) (map[string]any, error) {
	for _, name := range slices.Sorted(maps.Keys(data)) {
		if _, declared := t.Field(name); !declared {
			return nil, fmt.Errorf("type %s has no field %.64q", t.Handle, name)
		}
	}

	values, faults := map[string]any{}, FieldErrors{}
	for _, field := range t.FieldsWithTitle() {
		value, err := field.created(data[field.Name])
		if err != nil {
			faults[field.Name] = []string{field.Name + " " + err.Error()}
		}
		values[field.Name] = value
	}
	if len(faults) > 0 {
		return nil, faults
	}

	return values, nil
}

// created is what a create stores for the field, given what was sent for it,
// which is nil where it was left out.
func (f Field) created(raw jsontext.Value) (any, error) {
	if raw == nil && f.Default != nil {
		return f.defaultValue()
	}

	switch raw.Kind() {
	case jsontext.KindInvalid, jsontext.KindNull:
		return f.unset()
	case jsontext.KindString:
		text, err := unquote(raw)
		if err != nil {
			return nil, err
		}
		text = trimmed(text)
		if text == "" {
			return f.unset()
		}

		return f.fromString(text)
	}

	return f.fromLiteral(raw)
}

func (f Field) defaultValue() (any, error) {
	raw, err := json.Marshal(f.Default)
	if err != nil {
		return nil, err
	}

	return f.created(raw)
}

// unset is what a field given nothing stores. A required boolean has no
// unanswered state.
func (f Field) unset() (any, error) {
	switch {
	case !f.Required:
		return nil, nil
	case f.Type == Boolean:
		return false, nil
	}

	return nil, errors.New("is required")
}

// fromString takes a stripped string that is not blank.
func (f Field) fromString(text string) (any, error) {
	if strings.ContainsRune(text, 0) {
		return nil, errors.New("holds a NUL byte")
	}

	switch f.Type {
	case Text:
		if utf8.RuneCountInString(text) > f.maxLength() {
			return nil, fmt.Errorf("is longer than %d characters", f.maxLength())
		}

		return text, nil
	case Textarea:
		return text, nil
	case Select:
		if !slices.Contains(f.Options, text) {
			return nil, fmt.Errorf("must be one of %s", strings.Join(f.Options, ", "))
		}

		return text, nil
	case Date:
		day, _, _, err := parseTime(text)
		if err != nil {
			return nil, err
		}

		return date.Parse(day)
	case Moment:
		return storedMoment(text)
	case Integer, Number:
		return nil, errors.New("takes a number")
	}

	return nil, errors.New("takes true or false")
}

// storedMoment is the instant named, to the second. An offset can carry it
// outside the years that are stored.
func storedMoment(text string) (time.Time, error) {
	_, instant, _, err := parseTime(text)
	if err != nil {
		return time.Time{}, err
	}
	if instant.After(lastSecond) || instant.Format(time.DateOnly) < earliestDay {
		return time.Time{}, errors.New("is outside the years 1000 to 9999 in UTC")
	}

	return instant, nil
}

// fromLiteral takes what is neither a string nor null.
func (f Field) fromLiteral(raw jsontext.Value) (any, error) {
	isNumber := raw.Kind() == jsontext.KindNumber

	switch {
	case f.Type == Boolean:
		return decodeBoolean([]byte(raw))
	case f.Type == Integer && isNumber:
		return f.wholeWithinBounds(string(raw))
	case f.Type == Number && isNumber:
		value, err := decodeFinite([]byte(raw))
		if err != nil {
			return nil, errors.New("takes a finite number")
		}

		return value, f.checkBounds(value)
	case f.Type == Integer || f.Type == Number:
		return nil, errors.New("takes a number")
	}

	return nil, errors.New("takes a string")
}

// wholeWithinBounds keeps an integer within the signed 32 bits that every
// Mainstay app can store.
func (f Field) wholeWithinBounds(literal string) (int64, error) {
	value, err := wholeValue(literal)
	if err != nil {
		return 0, err
	}
	if value < math.MinInt32 || value > math.MaxInt32 {
		return 0, errOutOfRange
	}

	return value, f.checkBounds(float64(value))
}

func (f Field) checkBounds(value float64) error {
	if f.Min != nil && value < *f.Min {
		return fmt.Errorf("must be at least %v", *f.Min)
	}
	if f.Max != nil && value > *f.Max {
		return fmt.Errorf("must be at most %v", *f.Max)
	}

	return nil
}
