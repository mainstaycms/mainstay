package content

import (
	"encoding/json/jsontext"
	"encoding/json/v2"
	"errors"
	"fmt"
	"maps"
	"reflect"
	"slices"
	"time"
	"unicode/utf8"
)

// Held is what a draft holds: each value by field name as the JSON text it was
// saved with, "null" where left empty, so a document and a number keep every
// byte. A locale in Locales with no field is one the draft only adds.
type Held struct {
	Shared  map[string]string            `json:"shared"`
	Locales map[string]map[string]string `json:"locales"`
}

// IsEmpty says the draft changes nothing.
func (h Held) IsEmpty() bool {
	return len(h.Shared) == 0 && len(h.Locales) == 0
}

// DraftHead is what the body of a save says about which draft it saves, each
// member nil where the body has none.
type DraftHead struct {
	Type, Entry, Draft jsontext.Value
}

// ReadDraftHead reads a head, empty for a body that is no JSON object, which
// names no type.
// A JSON object holding a lone surrogate, or naming a member of its own twice,
// is an error.
func ReadDraftHead(body []byte) (DraftHead, error) {
	if !utf8.Valid(body) || !jsontext.Value(body).IsValid(jsontext.AllowDuplicateNames(true), jsontext.AllowInvalidUTF8(true)) ||
		jsontext.Value(body).Kind() != jsontext.KindBeginObject {
		return DraftHead{}, nil
	}
	members, err := bodyMembers(body)

	return DraftHead{Type: members["type"], Entry: members["entry"], Draft: members["draft"]}, err
}

// Handle is the type the save names, empty where it names none.
func (h DraftHead) Handle() (string, error) {
	switch h.Type.Kind() {
	case jsontext.KindInvalid, jsontext.KindNull:
		return "", nil
	case jsontext.KindString:
		handle, err := unquote(h.Type)

		return Trimmed(handle), err
	}

	return "", errors.New("type must be a string")
}

// IDs are the entry and the draft the save names, nil where it names none.
func (h DraftHead) IDs() (entry, draft *int64, err error) {
	if entry, err = headID("entry", h.Entry); err != nil {
		return nil, nil, err
	}
	draft, err = headID("draft", h.Draft)

	return entry, draft, err
}

func headID(name string, raw jsontext.Value) (*int64, error) {
	switch raw.Kind() {
	case jsontext.KindInvalid, jsontext.KindNull:
		return nil, nil
	case jsontext.KindString:
		if text, err := unquote(raw); err == nil && Trimmed(text) == "" {
			return nil, nil
		}
	case jsontext.KindNumber:
		id, err := wholeValue(string(raw))
		// An id no database holds is one that is not there.
		if errors.Is(err, errOutOfRange) {
			id, err = -1, nil
		}
		if err == nil {
			return &id, nil
		}
	}

	return nil, fmt.Errorf("%s takes an id", name)
}

// Draft is a save read: the locale written, and the values given by field name,
// each checked as an update checks it, except that required is not asked.
type Draft struct {
	Locale string
	Values map[string]any
	raw    map[string]jsontext.Value
}

// ParseDraft reads the body of a save. Faults in values come back together as
// FieldErrors; any other error is about the body, its locale or its keys.
func (t Type) ParseDraft(body []byte, locales Locales) (Draft, error) {
	request, err := t.readRequest(body, locales)
	if err != nil {
		return Draft{}, err
	}

	draft := Draft{Locale: request.locale, Values: map[string]any{}, raw: request.data}
	faults := FieldErrors{}
	for name, raw := range request.data {
		field, _ := t.Field(name)
		value, err := field.drafted(raw)
		if err != nil {
			faults[name] = []string{name + " " + err.Error()}
		}
		draft.Values[name] = value
		// Held as stored, so a block keeps the id the save gave it.
		if document, isContent := value.(Document); isContent && field.HoldsBlocks() {
			request.data[name] = document
		}
		// Held as what it means, so a null reads and publishes as the false it is compared as.
		if field.Type == Boolean && value == false {
			request.data[name] = jsontext.Value("false")
		}
	}
	if len(faults) > 0 {
		return Draft{}, faults
	}

	return draft, nil
}

// drafted is what a draft holds for a value given: as a create takes it, except
// that a required field left empty stays empty, a number too. A boolean has no
// empty state, and is false.
func (f Field) drafted(raw jsontext.Value) (any, error) {
	if f.Required && f.Type != Boolean && f.isEmpty(raw) {
		return nil, nil
	}
	if f.HoldsBlocks() && raw.Kind() == jsontext.KindBeginObject {
		return f.blockDocument(raw, drafted)
	}

	return f.created(raw)
}

func (f Field) isEmpty(raw jsontext.Value) bool {
	switch raw.Kind() {
	case jsontext.KindNull:
		return true
	case jsontext.KindString:
		text, err := unquote(raw)

		return err == nil && Trimmed(text) == ""
	case jsontext.KindBeginArray:
		var items []jsontext.Value

		return f.IsList() && json.Unmarshal(raw, &items) == nil && len(items) == 0
	}

	return false
}

// Merge is what the draft holds once the save is merged into it. A value equal
// to what is live is taken out of the draft. shared is the live entry in any
// locale, localized the live one in the locale written, each nil where there is
// none; writtenIn is the locales that are live.
func (t Type) Merge(held Held, save Draft, writtenIn []string, shared, localized *Entry) Held {
	merged := Held{Shared: maps.Clone(held.Shared), Locales: maps.Clone(held.Locales)}
	if merged.Shared == nil {
		merged.Shared = map[string]string{}
	}
	if merged.Locales == nil {
		merged.Locales = map[string]map[string]string{}
	}
	bucket := maps.Clone(merged.Locales[save.Locale])
	if bucket == nil {
		bucket = map[string]string{}
	}
	merged.Locales[save.Locale] = bucket

	for name, value := range save.Values {
		field, _ := t.Field(name)
		into, live := merged.Shared, shared
		if field.Localized {
			into, live = bucket, localized
		}
		switch {
		case live != nil && field.holdsSame(live.Values[name], value):
			delete(into, name)
		case value == nil:
			into[name] = "null"
		default:
			into[name] = string(save.raw[name])
		}
	}
	// A locale holding nothing stays only while the draft is what adds it.
	maps.DeleteFunc(merged.Locales, func(locale string, values map[string]string) bool {
		return len(values) == 0 && slices.Contains(writtenIn, locale)
	})

	return merged
}

func (f Field) holdsSame(live, given any) bool {
	return reflect.DeepEqual(f.comparable(live), f.comparable(given))
}

func (f Field) comparable(value any) any {
	if f.HoldsBlocks() {
		return f.comparableContent(value)
	}
	switch held := value.(type) {
	case time.Time:
		return formatMoment(held)
	case fmt.Stringer:
		return held.String()
	}

	return f.ColumnValue(value)
}

// raw is what the draft holds in one bucket for the fields the type declares
// there, so a value held for a field declared otherwise since is passed over.
func (t Type) raw(bucket map[string]string, localized bool) map[string]jsontext.Value {
	values := map[string]jsontext.Value{}
	for _, field := range t.AllFields() {
		if text, holds := bucket[field.Name]; holds && field.Localized == localized {
			values[field.Name] = jsontext.Value(text)
		}
	}

	return values
}

// HeldNames is the fields the draft holds, in declaration order: the shared
// ones, and by locale the localized ones of each locale it holds something in or
// adds to those that are live.
func (t Type) HeldNames(held Held, writtenIn []string) ([]string, map[string][]string) {
	names := func(bucket map[string]string, localized bool) []string {
		raw, listed := t.raw(bucket, localized), []string{}
		for _, field := range t.AllFields() {
			if _, holds := raw[field.Name]; holds {
				listed = append(listed, field.Name)
			}
		}

		return listed
	}

	locales := map[string][]string{}
	for locale, bucket := range held.Locales {
		if listed := names(bucket, true); len(listed) > 0 || !slices.Contains(writtenIn, locale) {
			locales[locale] = listed
		}
	}

	return names(held.Shared, false), locales
}

// Publication is what publishing a draft writes, one update for each locale in
// content locale order, the shared fields with the first. Where the entry or
// global is not written yet, the first carries the whole record. Every value is
// judged as a create judges it, so a required one held empty is refused and a
// required boolean is false, and the faults of every locale come back together.
func (t Type) Publication(held Held, locales Locales, writtenIn []string) ([]Update, error) {
	_, byLocale := t.HeldNames(held, writtenIn)
	var targets, written []string
	for _, locale := range locales {
		if _, holds := byLocale[locale]; holds {
			targets = append(targets, locale)
		}
		if slices.Contains(writtenIn, locale) {
			written = append(written, locale)
		}
	}
	if len(targets) == 0 {
		targets = append(written, locales[0])[:1]
	}

	updates := make([]Update, len(targets))
	faults := FieldErrors{}
	for index, locale := range targets {
		data := t.raw(held.Locales[locale], true)
		if index == 0 {
			maps.Copy(data, t.raw(held.Shared, false))
		}
		update, err := t.write(request{locale: locale, data: data}, writtenIn, index == 0 && len(writtenIn) == 0)
		if invalid, ok := errors.AsType[FieldErrors](err); ok {
			maps.Copy(faults, invalid)
		} else if err != nil {
			return nil, err
		}
		updates[index] = update
	}
	if len(faults) > 0 {
		return nil, faults
	}

	return updates, nil
}
