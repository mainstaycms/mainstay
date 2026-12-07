package content

import (
	"reflect"
	"testing"
	"time"

	"go.laravel.com/date"
)

func TestValidateRefusesBadDeclarations(t *testing.T) {
	declarations := map[string]Type{
		"upper handle":     {Handle: "Note", Label: "Note"},
		"reserved handle":  {Handle: "sites", Label: "Sites"},
		"entries suffix":   {Handle: "note_entries", Label: "Note"},
		"no label":         {Handle: "note"},
		"reserved name":    {Handle: "note", Label: "Note", Fields: []Field{{Name: "createdAt", Type: Text}}},
		"implicit title":   {Handle: "note", Label: "Note", Fields: []Field{{Name: "title", Type: Text}}},
		"snake name":       {Handle: "note", Label: "Note", Fields: []Field{{Name: "read_by", Type: Text}}},
		"unknown type":     {Handle: "note", Label: "Note", Fields: []Field{{Name: "text", Type: "blocks"}}},
		"select no option": {Handle: "note", Label: "Note", Fields: []Field{{Name: "mood", Type: Select}}},
		"options on text":  {Handle: "note", Label: "Note", Fields: []Field{{Name: "text", Type: Text, Options: []string{"a"}}}},
		"duplicate field":  {Handle: "note", Label: "Note", Fields: []Field{{Name: "text", Type: Text}, {Name: "text", Type: Text}}},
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
		if err := (Type{Handle: handle, Label: "Kept"}).Validate(); err == nil {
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
	ReadAt  *time.Time `json:"readAt"`
	On      date.Date  `json:"on"`
	Mood    string     `json:"mood" options:"calm,wild"`
}

func TestMustDeclareReadsAStruct(t *testing.T) {
	want := Type{Handle: "blog_entry", Label: "Blog Entry", Fields: []Field{
		{Name: "summary", Type: Textarea, Localized: true},
		{Name: "readAt", Type: Moment},
		{Name: "on", Type: Date, Required: true},
		{Name: "mood", Type: Select, Required: true, Options: []string{"calm", "wild"}},
	}}

	if got := MustDeclare[BlogEntry](); !reflect.DeepEqual(got, want) {
		t.Errorf("got %+v, want %+v", got, want)
	}
}

func TestMustDeclarePanicsOnWhatNoFieldHolds(t *testing.T) {
	for name, declare := range map[string]func() Type{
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
			declare()
		})
	}
}
