package content

import (
	"encoding/json"
	"testing"
)

// Localized throughout, so they decode together with the title.
var everyKind = Type{Handle: "thing", Label: "Thing", Fields: []Field{
	{Name: "count", Type: Integer, Required: true, Localized: true},
	{Name: "ratio", Type: Number, Localized: true},
	{Name: "done", Type: Boolean, Localized: true},
	{Name: "day", Type: Date, Localized: true},
	{Name: "at", Type: Moment, Localized: true},
	{Name: "mood", Type: Select, Options: []string{"calm", "wild"}, Localized: true},
	{Name: "note", Type: Text, Localized: true},
}}

func valuesOf(t *testing.T, document string) map[string]json.RawMessage {
	t.Helper()
	var values map[string]json.RawMessage
	if err := json.Unmarshal([]byte(document), &values); err != nil {
		t.Fatal(err)
	}

	return values
}

func TestDecodeValuesAcceptsEveryKind(t *testing.T) {
	values := valuesOf(t, `{"title":"A","count":3,"ratio":1.5,"done":false,"day":"2026-03-02","at":"2026-02-01T08:30:00Z","mood":"calm"}`)

	if _, err := everyKind.DecodeValues(values, true); err != nil {
		t.Error(err)
	}
}

func TestDecodeValuesRefuses(t *testing.T) {
	refused := map[string]string{
		"missing title":      `{"count":1}`,
		"missing required":   `{"title":"A"}`,
		"null required":      `{"title":"A","count":null}`,
		"unknown field":      `{"title":"A","count":1,"nope":1}`,
		"fractional integer": `{"title":"A","count":1.5}`,
		"string number":      `{"title":"A","count":1,"ratio":"1"}`,
		"string boolean":     `{"title":"A","count":1,"done":"true"}`,
		"bad date":           `{"title":"A","count":1,"day":"2026-13-01"}`,
		"offset moment":      `{"title":"A","count":1,"at":"2026-02-01T08:30:00+01:00"}`,
		"fractional moment":  `{"title":"A","count":1,"at":"2026-02-01T08:30:00.5Z"}`,
		"nul byte":           `{"title":"a\u0000b","count":1}`,
		"other option":       `{"title":"A","count":1,"mood":"sad"}`,
		"blank optional":     `{"title":"A","count":1,"note":"  "}`,
		"long text":          `{"title":"A","count":1,"note":"` + longText + `"}`,
	}

	for name, document := range refused {
		t.Run(name, func(t *testing.T) {
			if _, err := everyKind.DecodeValues(valuesOf(t, document), true); err == nil {
				t.Error("want an error")
			}
		})
	}
}

const longText = "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"
