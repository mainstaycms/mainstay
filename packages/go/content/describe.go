package content

import "strings"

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

func (t Type) Describe() Description {
	fields := t.AllFields()
	properties := make(map[string]map[string]any, len(fields))
	required := make([]string, 0, len(fields))
	for _, field := range fields {
		properties[field.Name] = field.jsonSchema()
		required = append(required, field.Name)
	}

	shape := "entry"
	if t.IsGlobal() {
		shape = string(Global)
	}

	return Description{
		Handle: t.Handle,
		Label:  t.Label,
		Shape:  shape,
		Input:  Input{Type: "object", Title: studlyCase(t.Handle), Properties: properties, Required: required},
		Public: t.Public,
	}
}

func (f Field) jsonSchema() map[string]any {
	if f.Type == Relation {
		return f.relationSchema()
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
