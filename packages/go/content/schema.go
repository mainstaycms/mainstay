package content

import (
	"encoding/json/v2"
	"fmt"
	"slices"
	"strings"
	"sync"
)

const schemaDialect = "https://json-schema.org/draft/2020-12/schema"

// The definitions no type owns. Capitalised, which no handle is.
const (
	documentDefinition  = "Document"
	nodeDefinition      = "Node"
	imageDefinition     = "Image"
	imageCopyDefinition = "ImageCopy"
	fileDefinition      = "File"
)

// mostClassesKept bounds the cache: the classes a site can reach are bounded by
// its declared types, not by its tokens, but that is two to the power of them, so
// past this a document is built for the request and not kept.
const mostClassesKept = 64

// Schemas keeps the schema document of each class of caller: what a document
// says depends only on which types the caller may read, and of which it sees the
// internal fields.
type Schemas struct {
	mutex     sync.Mutex
	documents map[string][]byte
}

// Document is the schema, as JSON, of every payload a caller who reads the types
// in readable, each as it reads it, is handed. declared is every type, which tells
// a type shown whole from one shown without its internal fields.
func (s *Schemas) Document(declared, readable Types) ([]byte, error) {
	class := classOf(declared, readable)

	s.mutex.Lock()
	defer s.mutex.Unlock()
	if document, built := s.documents[class]; built {
		return document, nil
	}

	document, err := json.Marshal(readable.Schema(), json.Deterministic(true))
	if err != nil {
		return nil, fmt.Errorf("encoding the schema: %w", err)
	}
	if s.documents == nil {
		s.documents = map[string][]byte{}
	}
	if len(s.documents) < mostClassesKept {
		s.documents[class] = document
	}

	return document, nil
}

// ClassesKept is how many classes are kept.
func (s *Schemas) ClassesKept() int {
	s.mutex.Lock()
	defer s.mutex.Unlock()

	return len(s.documents)
}

// classOf names the types a caller reads, with a "+" on those it sees whole.
func classOf(declared, readable Types) string {
	names := make([]string, len(readable))
	for index, view := range readable {
		names[index] = view.Handle
		if whole, _ := declared.Find(view.Handle); len(whole.Fields) == len(view.Fields) {
			names[index] += "+"
		}
	}

	return strings.Join(names, ",")
}

// Schema is the JSON Schema of the payloads of the types in readable.
func (readable Types) Schema() map[string]any {
	definitions := map[string]any{}
	for _, view := range readable {
		definitions[view.Handle] = view.payloadSchema(readable)
	}
	for name, definition := range sharedDefinitions() {
		definitions[name] = definition
	}

	return map[string]any{"$schema": schemaDialect, "$defs": definitions}
}

func definitionRef(name string) map[string]any {
	return map[string]any{"$ref": "#/$defs/" + name}
}

func sharedDefinitions() map[string]any {
	text := map[string]any{"type": "string"}
	whole := map[string]any{"type": "integer"}
	nullableText := map[string]any{"type": []string{"string", "null"}}

	return map[string]any{
		documentDefinition: documentSchema(map[string]any{"type": "array", "items": definitionRef(nodeDefinition)}),
		nodeDefinition:     map[string]any{"type": "object", "properties": map[string]any{"type": text}, "required": []string{"type"}},
		imageDefinition: closedObject(map[string]any{
			"id":    whole,
			"alt":   nullableText,
			"focal": map[string]any{"type": "array", "items": whole},
			"sizes": map[string]any{"type": "object", "additionalProperties": definitionRef(imageCopyDefinition)},
		}),
		imageCopyDefinition: closedObject(map[string]any{
			"src": text, "avif": text, "webp": text, "width": whole, "height": whole,
		}),
		fileDefinition: closedObject(map[string]any{
			"id": whole, "name": text, "type": text, "bytes": whole,
			"title": nullableText, "description": nullableText,
			"visibility": map[string]any{"enum": []string{PublicItem, RestrictedItem}},
			"url":        text,
		}),
	}
}

// documentSchema is the root of a rich text document, its nodes described by
// nodes: the contract leaves how far to the app.
func documentSchema(nodes map[string]any) map[string]any {
	return map[string]any{
		"type":       "object",
		"properties": map[string]any{"type": map[string]any{"const": "doc"}, "content": nodes},
		"required":   []string{"type", "content"},
	}
}

// closedObject holds exactly the keys of properties, every one required.
func closedObject(properties map[string]any) map[string]any {
	required := make([]string, 0, len(properties))
	for name := range properties {
		required = append(required, name)
	}
	slices.Sort(required)

	return map[string]any{
		"type": "object", "properties": properties, "required": required, "additionalProperties": false,
	}
}

// payloadSchema is the entry or global as a read hands it to a caller who reads
// the types in readable.
func (t Type) payloadSchema(readable Types) map[string]any {
	moment := map[string]any{"type": "string", "format": "date-time"}
	properties := map[string]any{
		"id":        map[string]any{"type": "integer"},
		"type":      map[string]any{"const": t.Handle},
		"locale":    map[string]any{"type": "string"},
		"createdAt": moment,
		"updatedAt": moment,
	}
	if !t.IsGlobal() {
		properties["uri"] = map[string]any{"type": []string{"string", "null"}}
	}
	for _, field := range t.AllFields() {
		properties[field.Name] = field.payloadSchema(readable)
	}

	return closedObject(properties)
}

// payloadSchema is what a read hands out for the field: what a write may give
// it, beside the payloads of the targets and the media a read puts in place of
// their ids.
func (f Field) payloadSchema(readable Types) map[string]any {
	switch {
	case f.HoldsRefs():
		return f.relationPayloadSchema(readable)
	case f.Type == RichText:
		// A stored value that is no document reads as null, a required field's too.
		return map[string]any{"anyOf": []any{definitionRef(documentDefinition), map[string]any{"type": "null"}}}
	case f.Type == Image:
		return map[string]any{"anyOf": []any{definitionRef(imageDefinition), f.inputSchema(readable)}}
	case f.Type == File:
		return map[string]any{"anyOf": []any{definitionRef(fileDefinition), f.inputSchema(readable)}}
	}

	return f.inputSchema(readable)
}

func (f Field) relationPayloadSchema(readable Types) map[string]any {
	forms := []any{f.referenceSchema(readable)}
	for _, handle := range f.readableTargets(readable) {
		forms = append(forms, definitionRef(handle))
	}

	if f.IsList() {
		return map[string]any{"type": "array", "items": oneOf(forms)}
	}
	if len(forms) == 1 {
		reference := forms[0].(map[string]any)
		makeNullable(reference)

		return reference
	}

	return map[string]any{"anyOf": append(forms, map[string]any{"type": "null"})}
}

// oneOf is the one form, or any of several.
func oneOf(forms []any) map[string]any {
	if len(forms) == 1 {
		return forms[0].(map[string]any)
	}

	return map[string]any{"anyOf": forms}
}
