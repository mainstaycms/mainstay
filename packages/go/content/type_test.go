package content

import (
	"fmt"
	"reflect"
	"slices"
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
		if got := (Type{Handle: handle}).Describe(nil).Input.Title; got != want {
			t.Errorf("handle %q: title %q, want %q", handle, got, want)
		}
	}
}

func TestDescribeMakesOptionalFieldsNullable(t *testing.T) {
	declared := Type{Handle: "blog_post", Label: "Blog Post", Fields: []Field{
		{Name: "mood", Type: Select, Options: []string{"calm"}},
	}}

	description := declared.Describe(nil)

	if description.Input.Title != "BlogPost" {
		t.Errorf("title %q, want BlogPost", description.Input.Title)
	}
	enum := description.Input.Properties["mood"]["enum"].([]any)
	if len(enum) != 2 || enum[1] != nil {
		t.Errorf("enum %v, want the option and null", enum)
	}
	if len(description.Input.Required) != 3 {
		t.Errorf("required %v, want title, content and mood", description.Input.Required)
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

type Banner struct {
	Heading string `json:"heading"`
}

func TestAGlobalHasNoPluralNoTitleAndCapabilitiesNamedByItsHandle(t *testing.T) {
	banner := MustDeclareGlobal[Banner](Options{Public: true})

	if !banner.IsGlobal() || len(banner.AllFields()) != 1 {
		t.Errorf("%+v", banner)
	}
	if got := banner.Capability(Edit); got != "edit_banner" {
		t.Errorf("got %s", got)
	}
	if got := banner.AllCapability(Publish); got != "publish_globals" {
		t.Errorf("got %s", got)
	}
	if got := banner.Describe(nil); got.Shape != "global" || got.Input.Properties["title"] != nil || got.Routed {
		t.Errorf("%+v", got)
	}
	if payload := banner.PayloadOf("en", Entry{Values: map[string]any{"heading": "h"}}, nil, Library{}); payload["title"] != nil || len(payload) != 6 {
		t.Errorf("%v", payload)
	} else if _, routed := payload["uri"]; routed {
		t.Errorf("a global has no uri: %v", payload)
	}

	capabilities := NewTypes(banner, Type{Handle: "note", Label: "Note", Plural: "notes"}).Capabilities()
	for _, want := range []string{"edit_banner", "publish_banner", "edit_globals", "edit_notes", "delete_notes"} {
		if !slices.Contains(capabilities, want) {
			t.Errorf("no %s in %v", want, capabilities)
		}
	}
	for _, refused := range []string{"edit_banners", "edit_published_banner", "edit_others_banner", "delete_banner"} {
		if slices.Contains(capabilities, refused) {
			t.Errorf("%s is no capability", refused)
		}
	}
}

func TestAGlobalWithAPluralOrAnEntryTypeWithAnotherShapeIsRefused(t *testing.T) {
	for name, declared := range map[string]Type{
		"a global with a plural":  {Handle: "banner", Label: "Banner", Shape: Global, Plural: "banners"},
		"another shape":           {Handle: "banner", Label: "Banner", Shape: "page", Plural: "banners"},
		"a global's reserved key": {Handle: "banner", Label: "Banner", Shape: Global, Fields: []Field{{Name: "id", Type: Text}}},
	} {
		if err := declared.Validate(); err == nil {
			t.Errorf("%s: want an error", name)
		}
	}
	if err := (Type{Handle: "banner", Label: "Banner", Shape: Global, Fields: []Field{{Name: "title", Type: Text}}}).Validate(); err == nil {
		t.Error("a global names no title, which is reserved as every name is")
	}
}

func TestAHandleIsSharedByEntryTypesAndGlobals(t *testing.T) {
	defer func() {
		if recover() == nil {
			t.Error("want a panic")
		}
	}()
	NewTypes(Type{Handle: "banner", Label: "Banner", Plural: "banners"}, Type{Handle: "banner", Label: "Banner", Shape: Global})
}

func TestARelationIsDeclaredToEntryTypesOnce(t *testing.T) {
	type Footer struct{}
	footer := MustDeclareGlobal[Footer](Options{})

	for name, field := range map[string]Field{
		"no target":       {Name: "to", Type: Relation},
		"twice":           {Name: "to", Type: Relation, To: []string{"note", "note"}},
		"a default":       {Name: "to", Type: Relation, To: []string{"note"}, Default: 1.0},
		"no relation":     {Name: "to", Type: Text, Many: true},
		"a global":        {Name: "to", Type: Relation, To: []string{"footer"}},
		"an unknown type": {Name: "to", Type: Relation, To: []string{"nope"}},
	} {
		note := Type{Handle: "note", Label: "Note", Plural: "notes", Fields: []Field{field}}
		if note.Validate() == nil && note.validateTargets(Types{note, footer}) == nil {
			t.Errorf("%s was taken", name)
		}
	}
}

func TestOnlyAnEntryHoldsTheTermsOfATaxonomyAndOnceEach(t *testing.T) {
	taxonomy := Type{Handle: "mood", Label: "Mood", Shape: Taxonomy, Plural: "moods"}
	terms := func(name, of string) Field { return Field{Name: name, Type: Terms, Of: of} }
	holder := func(shape Shape, fields ...Field) Type {
		held := Type{Handle: "song", Label: "Song", Shape: shape, Fields: fields}
		if shape != Global {
			held.Plural = "songs"
		}

		return held
	}

	for name, types := range map[string][]Type{
		"a global":      {taxonomy, holder(Global, terms("moods", "mood"))},
		"two fields":    {taxonomy, holder("", terms("moods", "mood"), terms("others", "mood"))},
		"no taxonomy":   {holder("", terms("moods", "mood"))},
		"an entry type": {{Handle: "mood", Label: "Mood", Plural: "moods"}, holder("", terms("moods", "mood"))},
	} {
		if !panics(func() { NewTypes(types...) }) {
			t.Errorf("terms on %s were declared", name)
		}
	}
	for name, field := range map[string]Field{
		"localized": {Name: "moods", Type: Terms, Of: "mood", Localized: true},
		"no of":     {Name: "moods", Type: Terms},
		"targets":   {Name: "moods", Type: Terms, Of: "mood", To: []string{"mood"}},
		"of a text": {Name: "moods", Type: Text, Of: "mood"},
	} {
		if err := holder("", field).Validate(); err == nil {
			t.Errorf("a terms field with %s was declared", name)
		}
	}
}

func panics(run func()) (panicked bool) {
	defer func() { panicked = recover() != nil }()
	run()

	return false
}
