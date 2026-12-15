package content

import (
	"bytes"
	"encoding/json"
	"encoding/json/jsontext"
	"errors"
	"fmt"
	"io"
	"regexp"
	"slices"
	"strconv"
	"strings"
)

// Document is the value of a rich text field: a ProseMirror document as the JSON
// text it was written as, which is what is stored and answered.
type Document = jsontext.Value

// maxNodeDepth is how many nodes a document nests, the root counted. Each is two
// levels of JSON, and a draft wraps a document in a few more, so past this one
// that was taken could not be stored: the encoder stops at 10000. An answer
// splices documents in (handlers.JSON), so what embeds one adds nothing to it.
const maxNodeDepth = 4500

type nodeRule struct {
	holds []string
	// filled says the node holds at least one child.
	filled bool
}

var (
	blockNodes  = []string{"paragraph", "heading", "blockquote", "code_block", "bullet_list", "ordered_list", "horizontal_rule"}
	inlineNodes = []string{"text", "hard_break"}
)

// The schema is closed: a node, mark, member or attribute that is not named
// here is refused, as a stored one could run script in a reader's page.
var nodeRules = map[string]nodeRule{
	"doc":             {holds: blockNodes, filled: true},
	"paragraph":       {holds: inlineNodes},
	"heading":         {holds: inlineNodes},
	"blockquote":      {holds: blockNodes, filled: true},
	"code_block":      {holds: []string{"text"}},
	"bullet_list":     {holds: []string{"list_item"}, filled: true},
	"ordered_list":    {holds: []string{"list_item"}, filled: true},
	"list_item":       {holds: blockNodes, filled: true},
	"horizontal_rule": {},
	"hard_break":      {},
	"text":            {},
}

// document takes a rich text value: its own bytes where the whole of it is
// within the schema, so what is checked is what is stored.
func (f Field) document(raw jsontext.Value) (any, error) {
	// A body is already known to be valid, with no name twice; a seed is not.
	if raw.Kind() != jsontext.KindBeginObject || !raw.IsValid() {
		return nil, errors.New("takes a document")
	}
	if f.HoldsBlocks() {
		return f.blockDocument(raw, written)
	}
	root, err := decodedNode(raw)
	if err != nil {
		return nil, err
	}
	if err := checkNode(root, []string{"doc"}, false, 1); err != nil {
		return nil, err
	}

	return raw.Clone(), nil
}

// isStoredDocument says a stored value is a document, which a read answers as
// stored: JSON whose root is an object with a "type" of "doc" and a "content"
// that is a list, a member named twice read as the last, as PHP and Rust read
// it. Anything else no write stores, and reads as null. Text nesting past what
// the encoder answers is none either.
func isStoredDocument(raw jsontext.Value) bool {
	decoder := jsontext.NewDecoder(bytes.NewReader(raw), jsontext.AllowDuplicateNames(true), jsontext.AllowInvalidUTF8(true))
	if token, err := decoder.ReadToken(); err != nil || token.Kind() != jsontext.KindBeginObject {
		return false
	}
	isDoc, holdsList := false, false
	for decoder.PeekKind() != jsontext.KindEndObject {
		token, err := decoder.ReadToken()
		if err != nil {
			return false
		}
		// Read before the value, which voids the token.
		name := token.String()
		value, err := decoder.ReadValue()
		if err != nil {
			return false
		}
		switch name {
		case "type":
			text, err := unquote(value)
			isDoc = err == nil && text == "doc"
		case "content":
			holdsList = value.Kind() == jsontext.KindBeginArray
		}
	}
	if _, err := decoder.ReadToken(); err != nil {
		return false
	}
	_, err := decoder.ReadToken()

	return errors.Is(err, io.EOF) && isDoc && holdsList
}

// blockDocument takes the content of a type that names blocks, and gives what is
// stored for it: the text as written, and each block's data as its fields hold it.
func (f Field) blockDocument(raw jsontext.Value, how reading) (any, error) {
	page, err := f.page(raw, how)
	if err != nil {
		return nil, err
	}

	document, err := page.written()
	if err != nil {
		return nil, err
	}
	// A block is stored with every field, which can be deeper than it was sent.
	if _, err := parseTree(document, maxBlockDepth); err != nil {
		return nil, err
	}

	return document, nil
}

// checkNode checks one node and what it holds, where allowed is the types that
// may stand here and marked says the parent's children may carry marks.
func checkNode(value any, allowed []string, marked bool, depth int) error {
	if depth > maxNodeDepth {
		return errors.New("nests too deep")
	}
	node, isObject := value.(map[string]any)
	if !isObject {
		return errors.New("holds a node that is no object")
	}
	nodeType, _ := node["type"].(string)
	if !slices.Contains(allowed, nodeType) {
		return fmt.Errorf("holds a node of type %.32q where it may not", nodeType)
	}

	var children []any
	for name, member := range node {
		var err error
		switch {
		case name == "type" || name == "text" && nodeType == "text":
		case name == "attrs":
			err = checkNodeAttributes(nodeType, member)
		case name == "content":
			var isList bool
			if children, isList = member.([]any); !isList {
				err = fmt.Errorf("holds a %s whose content is no list", nodeType)
			}
		case name == "marks":
			err = checkMarks(member, marked)
		default:
			err = fmt.Errorf("holds a %s with a member %.32q", nodeType, name)
		}
		if err != nil {
			return err
		}
	}
	if text, _ := node["text"].(string); nodeType == "text" && text == "" {
		return errors.New("holds a text node without text")
	}

	rule := nodeRules[nodeType]
	if rule.filled && len(children) == 0 {
		return fmt.Errorf("holds an empty %s", nodeType)
	}
	if len(rule.holds) == 0 && len(children) > 0 {
		return fmt.Errorf("holds a %s with content", nodeType)
	}
	childrenMarked := nodeType == "paragraph" || nodeType == "heading"
	for index, child := range children {
		holds := rule.holds
		if nodeType == "list_item" && index == 0 {
			holds = []string{"paragraph"}
		}
		if err := checkNode(child, holds, childrenMarked, depth+1); err != nil {
			return err
		}
	}

	return nil
}

func checkNodeAttributes(nodeType string, value any) error {
	attributes, isObject := value.(map[string]any)
	if !isObject {
		return fmt.Errorf("holds a %s whose attrs are no object", nodeType)
	}
	for name, attribute := range attributes {
		switch {
		case nodeType == "heading" && name == "level":
			if level, whole := wholeAttribute(attribute); !whole || level < 1 || level > 6 {
				return errors.New("holds a heading whose level is not 1 to 6")
			}
		case nodeType == "ordered_list" && name == "order":
			if _, whole := wholeAttribute(attribute); !whole {
				return errors.New("holds an ordered list whose order is not a whole number")
			}
		default:
			return fmt.Errorf("holds a %s with an attribute %.32q", nodeType, name)
		}
	}

	return nil
}

// wholeAttribute is a number written without point or exponent that fits 64 bits.
func wholeAttribute(value any) (int64, bool) {
	literal, isNumber := value.(json.Number)
	if !isNumber {
		return 0, false
	}
	whole, err := strconv.ParseInt(string(literal), 10, 64)

	return whole, err == nil
}

func checkMarks(value any, marked bool) error {
	marks, isList := value.([]any)
	if !isList {
		return errors.New("holds marks that are no list")
	}
	if len(marks) > 0 && !marked {
		return errors.New("holds a mark where none goes")
	}

	var seen []string
	for _, item := range marks {
		mark, isObject := item.(map[string]any)
		if !isObject {
			return errors.New("holds a mark that is no object")
		}
		markType, _ := mark["type"].(string)
		if !slices.Contains([]string{"link", "em", "strong", "code"}, markType) {
			return fmt.Errorf("holds a mark of type %.32q", markType)
		}
		if slices.Contains(seen, markType) {
			return fmt.Errorf("holds the mark %s twice on one node", markType)
		}
		seen = append(seen, markType)
		if err := checkMark(markType, mark); err != nil {
			return err
		}
	}

	return nil
}

func checkMark(markType string, mark map[string]any) error {
	attributes := map[string]any{}
	for name, member := range mark {
		switch name {
		case "type":
		case "attrs":
			var isObject bool
			if attributes, isObject = member.(map[string]any); !isObject {
				return fmt.Errorf("holds a %s whose attrs are no object", markType)
			}
		default:
			return fmt.Errorf("holds a %s with a member %.32q", markType, name)
		}
	}
	for name := range attributes {
		if markType != "link" || name != "href" {
			return fmt.Errorf("holds a %s with an attribute %.32q", markType, name)
		}
	}
	if href, _ := attributes["href"].(string); markType == "link" && !linkable(href) {
		return errors.New("holds a link whose href is not taken")
	}

	return nil
}

var (
	controlCharacter = regexp.MustCompile(`[\x00-\x1f\x7f]`)
	// Spelled out by case: (?i) would also take the long s for the s of https.
	takenScheme = regexp.MustCompile(`^([Hh][Tt][Tt][Pp][Ss]?|[Mm][Aa][Ii][Ll][Tt][Oo]|[Tt][Ee][Ll]):`)
)

// linkable judges an href as written, nothing stripped or decoded. A browser
// reads a scheme from the text before the first colon, and a renderer that does
// not escape & would decode a character reference into one.
func linkable(href string) bool {
	if href == "" || controlCharacter.MatchString(href) {
		return false
	}
	if takenScheme.MatchString(href) {
		return true
	}
	if end := strings.IndexAny(href, "/?#"); end >= 0 {
		href = href[:end]
	}

	return !strings.ContainsAny(href, ":&")
}
