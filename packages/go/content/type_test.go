package content

import "testing"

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
