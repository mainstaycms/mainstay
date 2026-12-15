package content

import (
	"encoding/json/jsontext"
	"encoding/json/v2"
	"strings"
	"testing"
)

func TestADocumentIsTakenAsTheBytesItWasWrittenAs(t *testing.T) {
	field := Field{Name: "body", Type: RichText}
	for _, raw := range []string{
		`{"type":"doc","content":[{"type":"paragraph"}]}`,
		`{"content":[{"content":[{"text":"a\u0000b","marks":[{"attrs":{"href":"/x"},"type":"link"},{"type":"em","attrs":{}}],"type":"text"},{"type":"hard_break","content":[]}],"type":"paragraph"}],"marks":[],"type":"doc"}`,
		`{"type":"doc","content":[{"type":"ordered_list","attrs":{"order":-9223372036854775808},"content":[{"type":"list_item","content":[{"type":"paragraph"},{"type":"code_block"}]}]},{"type":"heading","attrs":{"level":6}}]}`,
		nested(maxNodeDepth),
	} {
		value, err := field.created(jsontext.Value(raw))
		if err != nil {
			t.Errorf("%.100s: %v", raw, err)
			continue
		}
		if string(value.(Document)) != raw {
			t.Errorf("kept %.100s, want %.100s", value, raw)
		}
	}
}

func TestADocumentOutsideTheSchemaIsRefused(t *testing.T) {
	field := Field{Name: "body", Type: RichText}
	inDoc := func(node string) string { return `{"type":"doc","content":[` + node + `]}` }
	marked := func(marks string) string {
		return inDoc(`{"type":"paragraph","content":[{"type":"text","text":"x","marks":[` + marks + `]}]}`)
	}
	for _, raw := range []string{
		`5`, `[]`, `{}`, `{"type":"doc"}`, `{"type":"doc","content":[]}`,
		inDoc(`{"type":"image"}`),
		inDoc(`{"type":"paragraph","onclick":"x"}`),
		inDoc(`{"type":"paragraph","text":null}`),
		inDoc(`{"type":"paragraph","attrs":[]}`),
		inDoc(`{"type":"paragraph","content":null}`),
		inDoc(`{"type":"heading","attrs":{"level":2.0}}`),
		inDoc(`{"type":"heading","attrs":{"level":-0}}`),
		inDoc(`{"type":"list_item","content":[{"type":"paragraph"}]}`),
		inDoc(`{"type":"bullet_list","content":[{"type":"list_item","content":[{"type":"heading"}]}]}`),
		inDoc(`{"type":"code_block","content":[{"type":"text","text":"x","marks":[{"type":"em"}]}]}`),
		marked(`{"type":"em"},{"type":"em"}`),
		marked(`{"type":"link","attrs":{"href":"javascript:x"}}`),
		inDoc(`{"type":"paragraph","type":"script"}`),
		nested(maxNodeDepth + 1),
	} {
		if _, err := field.created(jsontext.Value(raw)); err == nil {
			t.Errorf("took %.100s", raw)
		}
	}
}

// nested is a document of that many nodes inside each other.
func nested(nodes int) string {
	quotes := nodes - 2

	return `{"type":"doc","content":[` + strings.Repeat(`{"type":"blockquote","content":[`, quotes) +
		`{"type":"paragraph"}` + strings.Repeat(`]}`, quotes) + `]}`
}

func TestAnHrefIsJudgedAsWritten(t *testing.T) {
	taken := []string{"https://x", "HtTp://x", "MAILTO:a@x", "tel:+31 20", "/docs", "#step:2", "?q=a&b", "//cdn/x", "javascript%3Aalert(1)", " "}
	refused := []string{"", "javascript:x", " https://x", "http\u017f://x", "data:x", "x:y", "a&b", "javascript&#58;x", "&#106;avascript:x", "/docs\n", "https://x/\x00", "\u007f/x"}
	for _, href := range taken {
		if !linkable(href) {
			t.Errorf("refused %q", href)
		}
	}
	for _, href := range refused {
		if linkable(href) {
			t.Errorf("took %q", href)
		}
	}
}

func TestAWriteWithANameTwiceDeepInADocumentIsRefused(t *testing.T) {
	declared := Type{Handle: "page", Fields: []Field{}}
	body := `{"data":{"title":"t","content":{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"x","marks":[{"type":"link","attrs":{"href":"javascript:x","href":"/x"}}]}]}]}}}}`

	if _, err := declared.ParseCreate([]byte(body), NewLocales("en")); err == nil {
		t.Fatal("took a body with href twice")
	}
}

func TestADescriptionKeepsTheFieldsOrder(t *testing.T) {
	declared := Type{Handle: "page", Fields: []Field{{Name: "aaa", Type: RichText, Required: true}}}

	described, err := json.Marshal(declared.Describe(Types{declared}))
	if err != nil {
		t.Fatal(err)
	}
	if text := string(described); !(strings.Index(text, `"title":{`) < strings.Index(text, `"content":{`) &&
		strings.Index(text, `"content":{`) < strings.Index(text, `"aaa":{`)) {
		t.Errorf("properties out of order: %s", text)
	}
}
