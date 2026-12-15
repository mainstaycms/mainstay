package content

import (
	"bytes"
	"encoding/json/jsontext"
	"errors"
	"io"
)

// maxBlockDepth is how many arrays and objects, one inside another, the content
// of a type naming blocks holds, as it is stored: far past the 512 PHP reads of
// a body. Blocks are encoded level by level into an answer, where an embedded
// entry's blocks come on top, three deep, and the encoder stops at 10000.
const maxBlockDepth = 2048

// A stored content is read deeper than one is written, as far as the encoder
// answers: a database edited by hand may hold it.
const maxStoredDepth = 10000

// jsonTree is a JSON value with what it holds, each part the bytes it was
// written as, a member named twice the last. It is read in one pass: reading each level's children from their
// bytes again would take quadratic time on a deep document.
type jsonTree struct {
	raw     jsontext.Value
	members map[string]*jsonTree
	items   []*jsonTree
}

func (t *jsonTree) kind() jsontext.Kind {
	if t == nil {
		return jsontext.KindInvalid
	}

	return t.raw.Kind()
}

// text is the string the value is, and false where it is none.
func (t *jsonTree) text() (string, bool) {
	if t.kind() != jsontext.KindString {
		return "", false
	}
	text, err := unquote(t.raw)

	return text, err == nil
}

func parseTree(raw jsontext.Value, limit int, options ...jsontext.Options) (*jsonTree, error) {
	decoder := jsontext.NewDecoder(bytes.NewReader(raw), options...)
	tree, err := readTree(decoder, raw, 1, limit)
	if err != nil {
		return nil, err
	}
	if _, err := decoder.ReadToken(); !errors.Is(err, io.EOF) {
		return nil, errors.New("takes a document")
	}

	return tree, nil
}

func readTree(decoder *jsontext.Decoder, source jsontext.Value, depth, limit int) (*jsonTree, error) {
	kind := decoder.PeekKind()
	if kind != jsontext.KindBeginObject && kind != jsontext.KindBeginArray {
		value, err := decoder.ReadValue()
		if err != nil {
			return nil, errors.New("takes a document")
		}
		end := decoder.InputOffset()

		return &jsonTree{raw: source[end-int64(len(value)) : end]}, nil
	}
	if depth > limit {
		return nil, errors.New("nests too deep")
	}

	if _, err := decoder.ReadToken(); err != nil {
		return nil, errors.New("takes a document")
	}
	start := decoder.InputOffset() - 1
	tree := &jsonTree{}
	if kind == jsontext.KindBeginObject {
		tree.members = map[string]*jsonTree{}
	}
	for next := decoder.PeekKind(); next != jsontext.KindEndObject && next != jsontext.KindEndArray; next = decoder.PeekKind() {
		name := ""
		if tree.members != nil {
			token, err := decoder.ReadToken()
			if err != nil {
				return nil, errors.New("takes a document")
			}
			name = token.String()
		}
		child, err := readTree(decoder, source, depth+1, limit)
		if err != nil {
			return nil, err
		}
		if tree.members != nil {
			tree.members[name] = child
		} else {
			tree.items = append(tree.items, child)
		}
	}
	if _, err := decoder.ReadToken(); err != nil {
		return nil, errors.New("takes a document")
	}
	tree.raw = source[start:decoder.InputOffset()]

	return tree, nil
}
