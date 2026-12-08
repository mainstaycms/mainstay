package content

import (
	"fmt"
	"reflect"
	"testing"
	"time"

	"go.laravel.com/date"
)

func TestValidateRefusesBadDeclarations(t *testing.T) {
	declarations := map[string]Type{
		"upper handle":     {Handle: "Note", Plural: "notes", Label: "Note"},
		"reserved handle":  {Handle: "sites", Plural: "notes", Label: "Sites"},
		"entries suffix":   {Handle: "note_entries", Plural: "notes", Label: "Note"},
		"no plural":        {Handle: "note", Label: "Note"},
		"upper plural":     {Handle: "note", Label: "Note", Plural: "Notes"},
		"no label":         {Handle: "note", Plural: "notes"},
		"reserved name":    {Handle: "note", Plural: "notes", Label: "Note", Fields: []Field{{Name: "createdAt", Type: Text}}},
		"implicit title":   {Handle: "note", Plural: "notes", Label: "Note", Fields: []Field{{Name: "title", Type: Text}}},
		"snake name":       {Handle: "note", Plural: "notes", Label: "Note", Fields: []Field{{Name: "read_by", Type: Text}}},
		"unknown type":     {Handle: "note", Plural: "notes", Label: "Note", Fields: []Field{{Name: "text", Type: "blocks"}}},
		"select no option": {Handle: "note", Plural: "notes", Label: "Note", Fields: []Field{{Name: "mood", Type: Select}}},
		"options on text":  {Handle: "note", Plural: "notes", Label: "Note", Fields: []Field{{Name: "text", Type: Text, Options: []string{"a"}}}},
		"duplicate field":  {Handle: "note", Plural: "notes", Label: "Note", Fields: []Field{{Name: "text", Type: Text}, {Name: "text", Type: Text}}},
	}
	bound := func(value float64) *float64 { return &value }
	for name, field := range map[string]Field{
		"min on text":            {Type: Text, Min: bound(1)},
		"max on a date":          {Type: Date, Max: bound(1)},
		"text max of 0":          {Type: Text, Max: bound(0)},
		"text max past 255":      {Type: Text, Max: bound(256)},
		"fraction on an integer": {Type: Integer, Min: bound(1.5)},
		"min above max":          {Type: Number, Min: bound(2), Max: bound(1)},
		"default out of bounds":  {Type: Integer, Max: bound(1), Default: 2.0},
		"default of no option":   {Type: Select, Options: []string{"a"}, Default: "b"},
		"blank default":          {Type: Text, Default: "  "},
		"default of wrong type":  {Type: Boolean, Default: "yes"},
	} {
		field.Name = "held"
		declarations[name] = Type{Handle: "note", Plural: "notes", Label: "Note", Fields: []Field{field}}
	}

	for name, declaration := range declarations {
		t.Run(name, func(t *testing.T) {
			if err := declaration.Validate(); err == nil {
				t.Error("want an error")
			}
		})
	}
}

func TestValidateRefusesHandlesPHPKeeps(t *testing.T) {
	for _, handle := range []string{
		"agent_conversations", "agent_conversation_messages", "media", "login", "logout",
		"users", "roles", "account", "dashboard", "settings", "mainstay_x",
	} {
		if err := (Type{Handle: handle, Label: "Kept", Plural: "kept"}).Validate(); err == nil {
			t.Errorf("handle %q: want an error", handle)
		}
	}
}

func TestDescribeTitlesAHandleWithEmptyWords(t *testing.T) {
	for handle, want := range map[string]string{"a_": "A", "a__b": "AB", "blog_post": "BlogPost"} {
		if got := (Type{Handle: handle}).Describe().Input.Title; got != want {
			t.Errorf("handle %q: title %q, want %q", handle, got, want)
		}
	}
}

func TestDescribeMakesOptionalFieldsNullable(t *testing.T) {
	declared := Type{Handle: "blog_post", Label: "Blog Post", Fields: []Field{
		{Name: "mood", Type: Select, Options: []string{"calm"}},
	}}

	description := declared.Describe()

	if description.Input.Title != "BlogPost" {
		t.Errorf("title %q, want BlogPost", description.Input.Title)
	}
	enum := description.Input.Properties["mood"]["enum"].([]any)
	if len(enum) != 2 || enum[1] != nil {
		t.Errorf("enum %v, want the option and null", enum)
	}
	if len(description.Input.Required) != 2 {
		t.Errorf("required %v, want title and mood", description.Input.Required)
	}
}

type BlogEntry struct {
	Summary *string    `json:"summary" cms:"textarea,localized"`
	ReadAt  *time.Time `json:"readAt" cms:"internal"`
	On      date.Date  `json:"on"`
	Mood    string     `json:"mood" options:"calm,wild"`
}

func TestMustDeclareReadsAStruct(t *testing.T) {
	want := Type{Handle: "blog_entry", Label: "Blog Entry", Plural: "blog_entries", Public: true, Fields: []Field{
		{Name: "summary", Type: Textarea, Localized: true},
		{Name: "readAt", Type: Moment, Internal: true},
		{Name: "on", Type: Date, Required: true},
		{Name: "mood", Type: Select, Required: true, Options: []string{"calm", "wild"}},
	}}

	if got := MustDeclare[BlogEntry](Options{Plural: "blog_entries", Public: true}); !reflect.DeepEqual(got, want) {
		t.Errorf("got %+v, want %+v", got, want)
	}
}

func TestMustDeclarePanicsOnWhatNoFieldHolds(t *testing.T) {
	for name, declare := range map[string]func(Options) Type{
		"no json tag": MustDeclare[struct{ Name string }],
		"slice": MustDeclare[struct {
			Tags []string `json:"tags"`
		}],
		"textarea integer": MustDeclare[struct {
			Count int `json:"count" cms:"textarea"`
		}],
		"unknown flag": MustDeclare[struct {
			Name string `json:"name" cms:"locallized"`
		}],
	} {
		t.Run(name, func(t *testing.T) {
			defer func() {
				if recover() == nil {
					t.Error("want a panic")
				}
			}()
			declare(Options{Plural: "things"})
		})
	}
}

func TestNewTypesRefusesAPluralWhoseCapabilitiesAreTaken(t *testing.T) {
	for _, plurals := range [][]string{{"entries"}, {"globals"}, {"notes", "notes"}, {"notes", "published_notes"}} {
		var declared []Type
		for index, plural := range plurals {
			declared = append(declared, Type{Handle: fmt.Sprintf("type%d", index), Plural: plural})
		}
		func() {
			defer func() {
				if recover() == nil {
					t.Errorf("plurals %q: want a panic", plurals)
				}
			}()
			NewTypes(declared...)
		}()
	}
}
