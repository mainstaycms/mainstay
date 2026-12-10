package content

import (
	"encoding/json/jsontext"
	"encoding/json/v2"
	"errors"
	"fmt"
	"slices"
	"strings"
)

// Ref names the entry a relation points at, its target. It is how the target is
// stored, whether or not it is still there.
type Ref struct {
	Type string `json:"type"`
	ID   int64  `json:"id"`
}

// DefaultDepth is how many levels of relations a read follows when it asks for
// no depth, and how deep the answer to a write goes.
const DefaultDepth = 1

// ParseDepth reads the raw depth query value, from 0 to most.
func ParseDepth(raw string, most int) (int, error) {
	return parseWholeNumber("depth", raw, DefaultDepth, 0, most)
}

// IsSingleID says the field is a relation to one entry of one type, which is
// stored as the target's id alone and can be filtered on.
func (f Field) IsSingleID() bool {
	return f.Type == Relation && !f.Many && len(f.To) == 1
}

func (t Type) validateTargets(types Types) error {
	for _, field := range t.Fields {
		for _, handle := range field.To {
			if target, declared := types.Find(handle); !declared || target.IsGlobal() {
				return fmt.Errorf("type %s field %q relates to %q, which is no entry type", t.Handle, field.Name, handle)
			}
		}
	}

	return nil
}

func validateRelation(field Field) error {
	switch {
	case field.Type != Relation && (len(field.To) > 0 || field.Many):
		return errors.New("has targets but is no relation")
	case field.Type != Relation:
		return nil
	case len(field.To) == 0:
		return errors.New("is a relation to no type")
	case len(slices.Compact(slices.Sorted(slices.Values(field.To)))) != len(field.To):
		return errors.New("names a target type twice")
	case field.Default != nil:
		return errors.New("is a relation, which has no default")
	}

	return nil
}

// relationFrom reads what a write gives a relation that is neither null nor a
// string. Whether the targets are there is for the database to say.
func (f Field) relationFrom(raw jsontext.Value) (any, error) {
	if !f.Many {
		return f.reference(raw)
	}
	if raw.Kind() != jsontext.KindBeginArray {
		return nil, errors.New("takes a list")
	}
	var items []jsontext.Value
	if err := json.Unmarshal(raw, &items); err != nil {
		return nil, errors.New("takes a list")
	}
	if len(items) == 0 {
		return f.unset()
	}

	refs := make([]Ref, len(items))
	named := make(map[Ref]bool, len(items))
	for index, item := range items {
		ref, err := f.reference(item)
		if err != nil {
			return nil, fmt.Errorf("item %d %w", index, err)
		}
		if named[ref] {
			return nil, fmt.Errorf("names %s %d twice", ref.Type, ref.ID)
		}
		named[ref] = true
		refs[index] = ref
	}

	return refs, nil
}

// reference is one target as a write names it: its id where the field has one
// target type, and its type and id where it has several.
func (f Field) reference(raw jsontext.Value) (Ref, error) {
	if len(f.To) == 1 {
		id, err := targetID(raw)

		return Ref{Type: f.To[0], ID: id}, err
	}

	var members map[string]jsontext.Value
	if raw.Kind() != jsontext.KindBeginObject || json.Unmarshal(raw, &members) != nil ||
		len(members) != 2 || members["type"] == nil || members["id"] == nil {
		return Ref{}, errors.New("takes an object of type and id")
	}
	handle, err := unquote(members["type"])
	handle = trimmed(handle)
	if err != nil || !slices.Contains(f.To, handle) {
		return Ref{}, fmt.Errorf("takes a type that is one of %s", strings.Join(f.To, ", "))
	}
	id, err := targetID(members["id"])

	return Ref{Type: handle, ID: id}, err
}

func targetID(raw jsontext.Value) (int64, error) {
	if raw.Kind() != jsontext.KindNumber {
		return 0, errors.New("takes an id")
	}
	id, err := wholeValue(string(raw))
	if err != nil {
		return 0, err
	}
	if id < 1 {
		return 0, errors.New("takes an id of at least 1")
	}

	return id, nil
}

// Refs is the targets a value of a relation names, none for null.
func Refs(value any) []Ref {
	switch held := value.(type) {
	case Ref:
		return []Ref{held}
	case []Ref:
		return held
	}

	return nil
}

// ColumnValue is the value as its column holds it: a relation to one entry of one
// type is the target's id, and any other relation is JSON.
func (f Field) ColumnValue(value any) any {
	if f.Type != Relation || value == nil {
		return value
	}
	if f.IsSingleID() {
		return value.(Ref).ID
	}
	// A Ref is a declared handle and an integer, which always encode.
	encoded, err := json.Marshal(value)
	if err != nil {
		panic(fmt.Sprintf("content: encoding references: %v", err))
	}

	return string(encoded)
}

// FromColumn is ColumnValue backwards, of what a column held. A list that holds
// nothing, null included, is empty rather than null.
func (f Field) FromColumn(column any) (any, error) {
	switch {
	case f.Type != Relation:
		return column, nil
	case column == nil && f.Many:
		return []Ref{}, nil
	case column == nil:
		return nil, nil
	case f.IsSingleID():
		return Ref{Type: f.To[0], ID: column.(int64)}, nil
	case f.Many:
		refs := []Ref{}
		err := json.Unmarshal([]byte(column.(string)), &refs)

		return refs, err
	}
	var ref Ref
	err := json.Unmarshal([]byte(column.(string)), &ref)

	return ref, err
}

// served is a relation's value in a payload: each target embedded where the read
// has its payload, and otherwise the reference, whatever the reason.
func (f Field) served(value any, embedded map[Ref]Payload) any {
	one := func(ref Ref) any {
		if payload, found := embedded[ref]; found && slices.Contains(f.To, ref.Type) {
			return payload
		}
		if len(f.To) == 1 && ref.Type == f.To[0] {
			return ref.ID
		}

		return ref
	}

	if f.Many {
		served := []any{}
		for _, ref := range Refs(value) {
			served = append(served, one(ref))
		}

		return served
	}
	if ref, held := value.(Ref); held {
		return one(ref)
	}

	return nil
}

// relationSchema is a relation's fragment of a type description. One to a single
// entry admits null even where it is required, as the contract says.
func (f Field) relationSchema() map[string]any {
	one := map[string]any{"type": "integer"}
	if len(f.To) > 1 {
		one = map[string]any{
			"type":                 "object",
			"properties":           map[string]any{"type": map[string]any{"enum": f.To}, "id": map[string]any{"type": "integer"}},
			"required":             []string{"type", "id"},
			"additionalProperties": false,
		}
	}
	if f.Many {
		return map[string]any{"type": "array", "items": one}
	}
	makeNullable(one)

	return one
}
