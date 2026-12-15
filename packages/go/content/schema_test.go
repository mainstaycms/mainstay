package content

import (
	"strings"
	"testing"
)

func schemaTypes() Types {
	return NewTypes(
		Type{Handle: "sample", Label: "Sample", Plural: "samples", Public: true, Fields: []Field{
			{Name: "code", Type: Text, Internal: true},
			{Name: "lede", Type: RichText, Required: true},
		}},
		Type{Handle: "scrap", Label: "Scrap", Plural: "scraps"},
		Type{Handle: "link", Label: "Link", Plural: "links", Public: true, Fields: []Field{
			{Name: "either", Type: Relation, To: []string{"sample", "scrap"}},
		}},
	)
}

func TestASchemaNamesNoTypeItsReaderMayNotRead(t *testing.T) {
	declared := schemaTypes()
	nobody := Types{declared[0].WithoutInternalFields(), declared[2]}

	document, err := (&Schemas{}).Document(declared, nobody)
	if err != nil {
		t.Fatal(err)
	}

	if strings.Contains(string(document), "scrap") || strings.Contains(string(document), "code") {
		t.Errorf("the document names what nobody may not see: %s", document)
	}
	if !strings.Contains(string(document), `"either":{"anyOf":[{"additionalProperties":false,"properties":{"id":{"type":"integer"},"type":{"type":"string"}}`) {
		t.Errorf("the reference to several types is not any string: %s", document)
	}
}

func TestASchemaNamesEveryTargetToWhoReadsThemAll(t *testing.T) {
	declared := schemaTypes()

	document, err := (&Schemas{}).Document(declared, declared)
	if err != nil {
		t.Fatal(err)
	}

	for _, wanted := range []string{`"enum":["sample","scrap"]`, `"code":`, `"$ref":"#/$defs/scrap"`} {
		if !strings.Contains(string(document), wanted) {
			t.Errorf("the document lacks %s: %s", wanted, document)
		}
	}
}

func TestARequiredRichTextTakesNullInAPayloadAndNotInAWrite(t *testing.T) {
	field := schemaTypes()[0].Fields[1]

	if got := field.payloadSchema(nil)["anyOf"].([]any); len(got) != 2 {
		t.Errorf("a payload takes a document or null: %v", got)
	}
	if _, nullable := field.inputSchema(nil)["type"].([]string); nullable {
		t.Error("a write must not take null for a required rich text")
	}
}

func TestSchemasAreKeptByWhatTheCallerSees(t *testing.T) {
	declared := schemaTypes()
	schemas := &Schemas{}

	whole, _ := schemas.Document(declared, declared)
	stripped, _ := schemas.Document(declared, Types{declared[0].WithoutInternalFields(), declared[1], declared[2]})
	again, _ := schemas.Document(declared, declared)

	if string(whole) == string(stripped) || string(whole) != string(again) || len(schemas.documents) != 2 {
		t.Errorf("classes %d, equal %v", len(schemas.documents), string(whole) == string(again))
	}
}

func TestHoweverManyClassesAreAskedForOnlyAFewAreKeptAndEachCallerIsToldItsOwn(t *testing.T) {
	var declared Types
	for _, handle := range []string{"a", "b", "c", "d", "e", "f", "g", "h"} {
		declared = append(declared, Type{Handle: handle, Label: handle, Plural: handle, Public: true, Fields: []Field{
			{Name: handle + "_secret", Type: Text, Internal: true},
		}})
	}
	declared = NewTypes(declared...)
	schemas := &Schemas{}

	for mask := 0; mask < 1<<len(declared); mask++ {
		var readable Types
		for index, candidate := range declared {
			if mask&(1<<index) == 0 {
				candidate = candidate.WithoutInternalFields()
			}
			readable = append(readable, candidate)
		}

		document, err := schemas.Document(declared, readable)
		if err != nil {
			t.Fatal(err)
		}
		for index, candidate := range declared {
			if got, want := strings.Contains(string(document), candidate.Handle+"_secret"), mask&(1<<index) != 0; got != want {
				t.Fatalf("mask %d: %s's internal field told is %v, want %v", mask, candidate.Handle, got, want)
			}
		}
	}

	if kept := schemas.ClassesKept(); kept > mostClassesKept {
		t.Errorf("%d classes kept, at most %d", kept, mostClassesKept)
	}
}
