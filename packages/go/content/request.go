package content

import (
	"encoding/json/jsontext"
	"encoding/json/v2"
	"errors"
	"fmt"
	"maps"
	"slices"
)

// request is the body of a create or an update once it is known to be an object
// with a locale that is one of the site's and keys that are the type's fields.
// A field the body names is in data, its value still raw.
type request struct {
	locale string
	data   map[string]jsontext.Value
}

// readRequest is the one reading of a write's body: its faults are about the
// body, its locale or its keys, and never about a value.
func (t Type) readRequest(body []byte, locales Locales) (request, error) {
	raw, err := decodeRequest(body)
	if err != nil {
		return request{}, err
	}
	if raw.Data.Kind() != jsontext.KindBeginObject {
		return request{}, errors.New("data must be an object of fields")
	}
	var data map[string]jsontext.Value
	if err := json.Unmarshal(raw.Data, &data); err != nil {
		return request{}, fmt.Errorf("reading data: %w", err)
	}

	locale, err := locales.fromBody(raw.Locale)
	if err != nil {
		return request{}, err
	}
	for _, name := range slices.Sorted(maps.Keys(data)) {
		if _, declared := t.Field(name); !declared {
			return request{}, fmt.Errorf("type %s has no field %.64q", t.Handle, name)
		}
	}

	return request{locale: locale, data: data}, nil
}

type rawRequest struct {
	Data   jsontext.Value `json:"data"`
	Locale jsontext.Value `json:"locale"`
}

func decodeRequest(body []byte) (rawRequest, error) {
	// The decoder refuses invalid UTF-8, a lone surrogate and a repeated name.
	var raw rawRequest
	if err := json.Unmarshal(body, &raw); err != nil {
		return rawRequest{}, errors.New("the body must be a JSON object, with no name twice")
	}

	return raw, nil
}

// NamesLocale says whether a write's body names a locale to write in. A body that
// cannot be read as a JSON object names none, and is refused in its turn.
func NamesLocale(body []byte) bool {
	raw, err := decodeRequest(body)
	if err != nil {
		return false
	}
	switch raw.Locale.Kind() {
	case jsontext.KindInvalid, jsontext.KindNull:
		return false
	case jsontext.KindString:
		name, err := unquote(raw.Locale)

		return err != nil || trimmed(name) != ""
	}

	return true
}
