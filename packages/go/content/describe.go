package content

import (
	"bytes"
	"encoding/json/jsontext"
	"encoding/json/v2"
	"strings"
)

// Description is a type as GET /types serves it.
type Description struct {
	Handle string `json:"handle"`
	Label  string `json:"label"`
	Shape  string `json:"shape"`
	Routed bool   `json:"routed"`
	Public bool   `json:"public"`
	Input  Input  `json:"input"`
}

type Input struct {
	Type                 string                    `json:"type"`
	Title                string                    `json:"title"`
	Properties           map[string]map[string]any `json:"properties"`
	Required             []string                  `json:"required"`
	AdditionalProperties bool                      `json:"additionalProperties"`
}

// MarshalJSONTo writes the properties in the order of the fields, which a map
// does not keep and Required does.
func (i Input) MarshalJSONTo(encoder *jsontext.Encoder) error {
	var properties bytes.Buffer
	ordered := jsontext.NewEncoder(&properties)
	if err := ordered.WriteToken(jsontext.BeginObject); err != nil {
		return err
	}
	for _, name := range i.Required {
		if err := ordered.WriteToken(jsontext.String(name)); err != nil {
			return err
		}
		if err := json.MarshalEncode(ordered, i.Properties[name]); err != nil {
			return err
		}
	}
	if err := ordered.WriteToken(jsontext.EndObject); err != nil {
		return err
	}

	type plain Input

	return json.MarshalEncode(encoder, struct {
		plain
		// Shadows the map.
		Properties jsontext.Value `json:"properties"`
	}{plain(i), properties.Bytes()})
}

// Describe is the type as a caller who may read the types in readable knows it.
func (t Type) Describe(readable Types) Description {
	fields := t.AllFields()
	properties := make(map[string]map[string]any, len(fields))
	required := make([]string, 0, len(fields))
	for _, field := range fields {
		properties[field.Name] = field.inputSchema(readable)
		required = append(required, field.Name)
	}

	shape := "entry"
	if t.Shape != "" {
		shape = string(t.Shape)
	}

	return Description{
		Handle: t.Handle,
		Label:  t.Label,
		Shape:  shape,
		Input:  Input{Type: "object", Title: studlyCase(t.Handle), Properties: properties, Required: required},
		Public: t.Public,
		Routed: !t.Route.IsZero(),
	}
}

// inputSchema is what a write may give the field, which a scalar's payload is
// held to as well.
func (f Field) inputSchema(readable Types) map[string]any {
	if f.HoldsRefs() {
		return f.relationInputSchema(readable)
	}
	// No item is chosen by null, so the id admits it even where it is required.
	if f.IsMedia() {
		return map[string]any{"type": []string{"integer", "null"}}
	}
	schema := map[string]any{}
	switch f.Type {
	case Text:
		schema["type"], schema["maxLength"] = "string", f.maxLength()
	case Textarea:
		schema["type"] = "string"
	case Integer:
		schema["type"] = "integer"
	case Number:
		schema["type"] = "number"
	case Boolean:
		schema["type"] = "boolean"
	case Date:
		schema["type"], schema["format"] = "string", "date"
	case Moment:
		schema["type"], schema["format"] = "string", "date-time"
	case Select:
		schema["type"], schema["enum"] = "string", f.Options
	case RichText:
		schema = documentSchema(map[string]any{"type": "array"})
	}

	if f.Type == Integer || f.Type == Number {
		if f.Min != nil {
			schema["minimum"] = *f.Min
		}
		if f.Max != nil {
			schema["maximum"] = *f.Max
		}
	}

	if !f.Required {
		makeNullable(schema)
	}

	return schema
}

func makeNullable(schema map[string]any) {
	schema["type"] = []string{schema["type"].(string), "null"}
	if options, isSelect := schema["enum"].([]string); isSelect {
		schema["enum"] = append(append([]any{}, toAny(options)...), nil)
	}
}

func toAny(options []string) []any {
	items := make([]any, len(options))
	for index, option := range options {
		items[index] = option
	}

	return items
}

func studlyCase(handle string) string {
	var studly strings.Builder
	for _, word := range strings.Split(handle, "_") {
		if word == "" {
			continue
		}
		studly.WriteString(strings.ToUpper(word[:1]) + word[1:])
	}

	return studly.String()
}
