package content

import (
	"bytes"
	"encoding/json/jsontext"
	"errors"
	"fmt"
	"io"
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
	members, err := bodyMembers(body)
	if err != nil {
		return request{}, err
	}
	if members["data"].Kind() != jsontext.KindBeginObject {
		return request{}, errors.New("data must be an object of fields")
	}
	data, err := bodyMembers(members["data"])
	if err != nil {
		return request{}, fmt.Errorf("reading data: %w", err)
	}

	locale, err := locales.fromBody(members["locale"])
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

// bodyMembers is the members of a JSON object, each as written. A lone surrogate
// anywhere and a name the object itself holds twice are errors; what is inside a
// member is for whoever reads it.
func bodyMembers(body []byte) (map[string]jsontext.Value, error) {
	notObject := errors.New("the body must be a JSON object, with no name twice")
	decoder := jsontext.NewDecoder(bytes.NewReader(body), jsontext.AllowDuplicateNames(true))
	if open, err := decoder.ReadToken(); err != nil || open.Kind() != jsontext.KindBeginObject {
		return nil, notObject
	}
	members := map[string]jsontext.Value{}
	for decoder.PeekKind() != jsontext.KindEndObject {
		token, err := decoder.ReadToken()
		if err != nil {
			return nil, notObject
		}
		name := token.String()
		value, err := decoder.ReadValue()
		if _, twice := members[name]; err != nil || twice {
			return nil, notObject
		}
		members[name] = value.Clone()
	}
	if _, err := decoder.ReadToken(); err != nil {
		return nil, notObject
	}
	if _, err := decoder.ReadToken(); !errors.Is(err, io.EOF) {
		return nil, notObject
	}

	return members, nil
}

// NamesLocale says whether a write's body names a locale to write in. A body that
// cannot be read as a JSON object names none, and is refused in its turn.
func NamesLocale(body []byte) bool {
	members, err := bodyMembers(body)
	if err != nil {
		return false
	}
	locale := members["locale"]
	switch locale.Kind() {
	case jsontext.KindInvalid, jsontext.KindNull:
		return false
	case jsontext.KindString:
		name, err := unquote(locale)

		return err != nil || Trimmed(name) != ""
	}

	return true
}
