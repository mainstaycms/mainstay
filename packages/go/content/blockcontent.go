package content

import (
	"bytes"
	"crypto/rand"
	"encoding/json"
	"encoding/json/jsontext"
	jsonv2 "encoding/json/v2"
	"errors"
	"fmt"
	"iter"
	"slices"
	"time"
	"unicode/utf8"

	"go.laravel.com/date"
)

// Page is the content of a type that names blocks, read: its text as it was
// written, and each block's data as the values of its fields.
type Page struct {
	// The root's attrs and marks, as written.
	attrs, marks jsontext.Value
	nodes        []pageNode
	// repeatsID says two blocks have one id, which only a stored content may.
	repeatsID bool
}

// pageNode is a block, or else a node of text as it was written.
type pageNode struct {
	text  jsontext.Value
	block *pageBlock
}

type pageBlock struct {
	id       string
	declared Block
	data     map[string]any
	marks    jsontext.Value
	children []pageNode
}

type reading int

const (
	// A write refuses whatever is not as declared.
	written reading = iota
	// A draft's save is a write that does not ask what is required.
	drafted
	// What is stored is read as what a write would have made of it.
	stored
)

type pageReader struct {
	registry Blocks
	reading  reading
	ids      map[string]bool
	repeats  bool
}

// HoldsBlocks says the field is the content of a type that names blocks.
func (f Field) HoldsBlocks() bool {
	return len(f.listed) > 0
}

// place is what may stand in the content of a node.
type place struct {
	blocks []string
	text   bool
	// held is how many nodes are around those in it.
	held int
}

// page reads a content of the field's blocks.
func (f Field) page(raw jsontext.Value, how reading) (*Page, error) {
	limit, options := maxBlockDepth, []jsontext.Options(nil)
	// A member named twice is read as the last, as PHP and Rust read it.
	if how == stored {
		limit, options = maxStoredDepth, []jsontext.Options{jsontext.AllowDuplicateNames(true)}
	}
	tree, err := parseTree(raw, limit, options...)
	if err != nil {
		return nil, err
	}
	reader := pageReader{registry: f.registry, reading: how, ids: map[string]bool{}}
	page := &Page{}
	if tree.kind() != jsontext.KindBeginObject {
		return nil, errors.New("takes a document")
	}
	content := tree.members["content"]
	if rootType, _ := tree.members["type"].text(); how == stored && (rootType != "doc" || content.kind() != jsontext.KindBeginArray) {
		return nil, errors.New("takes a document")
	}
	if attrs := tree.members["attrs"]; attrs != nil {
		page.attrs = attrs.raw
	}
	if marks := tree.members["marks"]; marks != nil {
		page.marks = marks.raw
	}
	if how != stored {
		if err := checkRoot(tree); err != nil {
			return nil, err
		}
	}
	if content != nil {
		page.nodes, err = reader.nodes(content.items, place{blocks: f.listed, text: true, held: 1})
	}
	page.repeatsID = reader.repeats

	return page, err
}

// checkRoot holds the root to the schema of a document, its content aside.
func checkRoot(root *jsonTree) error {
	if rootType, _ := root.members["type"].text(); rootType != "doc" {
		return errors.New("takes a document")
	}
	if content := root.members["content"]; content.kind() != jsontext.KindBeginArray || len(content.items) == 0 {
		return errors.New("holds an empty doc")
	}
	for name, member := range root.members {
		var value any
		if name == "attrs" || name == "marks" {
			var err error
			if value, err = decodedNode(member.raw); err != nil {
				return err
			}
		}
		var err error
		switch name {
		case "type", "content":
		case "attrs":
			err = checkNodeAttributes("doc", value)
		case "marks":
			err = checkMarks(value, false)
		default:
			err = fmt.Errorf("holds a doc with a member %.32q", name)
		}
		if err != nil {
			return err
		}
	}

	return nil
}

// decodedNode keeps a number as written, which a level of 2.0 is judged by.
func decodedNode(raw jsontext.Value) (any, error) {
	decoder := json.NewDecoder(bytes.NewReader(raw))
	decoder.UseNumber()
	var value any
	if err := decoder.Decode(&value); err != nil {
		return nil, errors.New("takes a document")
	}

	return value, nil
}

func isBlockNode(node *jsonTree) bool {
	if node.kind() != jsontext.KindBeginObject {
		return false
	}
	nodeType, _ := node.members["type"].text()

	return nodeType == "block"
}

func (r *pageReader) nodes(items []*jsonTree, in place) ([]pageNode, error) {
	var nodes []pageNode
	for _, item := range items {
		switch {
		case isBlockNode(item):
			block, err := r.block(item, in)
			if err != nil {
				return nil, err
			}
			if block != nil {
				nodes = append(nodes, pageNode{block: block})
			}
		case r.reading == stored:
			if in.text {
				nodes = append(nodes, pageNode{text: item.raw})
			}
		case !in.text:
			return nil, errors.New("holds text in a block that holds none")
		default:
			value, err := decodedNode(item.raw)
			if err == nil {
				err = checkNode(value, blockNodes, false, in.held+1)
			}
			if err != nil {
				return nil, err
			}
			nodes = append(nodes, pageNode{text: item.raw})
		}
	}

	return nodes, nil
}

// block reads one block node, and nothing for a stored one whose type its place
// does not name.
func (r *pageReader) block(node *jsonTree, in place) (*pageBlock, error) {
	strict := r.reading != stored
	attrs := node.members["attrs"]
	if attrs.kind() != jsontext.KindBeginObject {
		if strict {
			return nil, errors.New("holds a block whose attrs are no object")
		}

		return nil, nil
	}
	handle, _ := attrs.members["type"].text()
	// A write strips it; a stored one is read as stored, as PHP and Rust read it.
	if strict {
		handle = Trimmed(handle)
	}
	declared, found := r.registry.find(handle)
	if !found || !slices.Contains(in.blocks, handle) {
		if strict {
			return nil, fmt.Errorf("holds a block of type %.32q where it may not", handle)
		}

		return nil, nil
	}
	if strict {
		if err := checkBlockMembers(node, attrs); err != nil {
			return nil, err
		}
	}

	block := &pageBlock{declared: declared}
	if marks := node.members["marks"]; marks != nil && string(marks.raw) == "[]" {
		block.marks = marks.raw
	}
	var err error
	if block.id, err = r.id(attrs.members["id"]); err != nil {
		return nil, err
	}
	if block.data, err = r.data(declared, attrs.members["data"]); err != nil {
		return nil, err
	}
	content := node.members["content"]
	if content == nil {
		return block, nil
	}
	if content.kind() != jsontext.KindBeginArray {
		if strict {
			return nil, errors.New("holds a block whose content is no list")
		}

		return block, nil
	}
	block.children, err = r.nodes(content.items, place{blocks: declared.Blocks, text: declared.Text, held: in.held + 1})

	return block, err
}

func checkBlockMembers(node, attrs *jsonTree) error {
	for name := range node.members {
		if !slices.Contains([]string{"type", "attrs", "content", "marks"}, name) {
			return fmt.Errorf("holds a block with a member %.32q", name)
		}
	}
	for name := range attrs.members {
		if !slices.Contains([]string{"id", "type", "data"}, name) {
			return fmt.Errorf("holds a block with an attribute %.32q", name)
		}
	}
	if marks := node.members["marks"]; marks != nil && (marks.kind() != jsontext.KindBeginArray || len(marks.items) > 0) {
		return errors.New("holds a block with marks")
	}

	return nil
}

// id is the block's id stripped, one of its own where it has none.
func (r *pageReader) id(given *jsonTree) (string, error) {
	id, isText := given.text()
	id = Trimmed(id)
	if r.reading != stored {
		switch {
		case !isText && given != nil && given.kind() != jsontext.KindNull:
			return "", errors.New("holds a block whose id is no string")
		case utf8.RuneCountInString(id) > MaxTextLength:
			return "", fmt.Errorf("holds a block whose id is longer than %d characters", MaxTextLength)
		}
	}
	// A stored one no write takes is replaced, as a blank one is.
	if id == "" || utf8.RuneCountInString(id) > MaxTextLength {
		return rand.Text(), nil
	}
	if r.ids[id] {
		r.repeats = true
		if r.reading != stored {
			return "", fmt.Errorf("holds two blocks with the id %.32q", id)
		}

		return rand.Text(), nil
	}
	r.ids[id] = true

	return id, nil
}

// data is every field the block declares, each as a create takes it.
func (r *pageReader) data(declared Block, given *jsonTree) (map[string]any, error) {
	text, isText := given.text()
	switch {
	case given.kind() == jsontext.KindBeginObject, given == nil, given.kind() == jsontext.KindNull,
		given.kind() == jsontext.KindBeginArray && len(given.items) == 0,
		isText && Trimmed(text) == "":
	case r.reading != stored:
		return nil, errors.New("holds a block whose data is no object")
	}
	var members map[string]*jsonTree
	if given != nil {
		members = given.members
	}
	if r.reading != stored {
		for name := range members {
			if !slices.ContainsFunc(declared.Fields, func(field Field) bool { return field.Name == name }) {
				return nil, fmt.Errorf("holds a %s with no field %.32q", declared.Handle, name)
			}
		}
	}

	data := make(map[string]any, len(declared.Fields))
	for _, field := range declared.Fields {
		var raw jsontext.Value
		if member := members[field.Name]; member != nil {
			raw = member.raw
		}
		value, err := r.value(field, raw)
		if err != nil {
			return nil, fmt.Errorf("holds a %s whose %s %w", declared.Handle, field.Name, err)
		}
		data[field.Name] = value
	}

	return data, nil
}

func (r *pageReader) value(field Field, raw jsontext.Value) (any, error) {
	switch {
	case r.reading == written:
		return field.created(raw)
	case r.reading == drafted && raw == nil && field.Default == nil && field.Required && field.Type != Boolean:
		return nil, nil
	case r.reading == drafted:
		return field.drafted(raw)
	// A document stored around the API is answered as stored, as anywhere, and
	// anything else in its place is none.
	case field.Type == RichText && isStoredDocument(raw):
		return raw, nil
	case field.Type == RichText:
		return nil, nil
	}
	value, err := field.unbounded().created(raw)
	if err != nil {
		return nil, nil
	}

	return value, nil
}

// unbounded is the field without its limits: a value stored before they were
// narrowed reads as it is, as an entry's does, or writing a read back would drop
// it.
func (f Field) unbounded() Field {
	f.Min, f.Max = nil, nil
	if f.Type == Text || f.Type == Select {
		f.Type = Textarea
	}

	return f
}

// written is the content as it is stored.
func (p *Page) written() (Document, error) {
	var buffer bytes.Buffer
	buffer.WriteString(`{"type":"doc"`)
	writeMember(&buffer, "attrs", p.attrs)
	writeMember(&buffer, "marks", p.marks)
	buffer.WriteString(`,"content":`)
	if err := writeNodes(&buffer, p.nodes); err != nil {
		return nil, err
	}
	buffer.WriteByte('}')

	return buffer.Bytes(), nil
}

func writeMember(buffer *bytes.Buffer, name string, value jsontext.Value) {
	if value != nil {
		buffer.WriteString(`,"` + name + `":`)
		buffer.Write(value)
	}
}

func writeNodes(buffer *bytes.Buffer, nodes []pageNode) error {
	buffer.WriteByte('[')
	for index, node := range nodes {
		if index > 0 {
			buffer.WriteByte(',')
		}
		if node.block == nil {
			buffer.Write(node.text)
			continue
		}
		if err := writeBlock(buffer, node.block); err != nil {
			return err
		}
	}
	buffer.WriteByte(']')

	return nil
}

func writeBlock(buffer *bytes.Buffer, block *pageBlock) error {
	// Strings always encode.
	id, _ := jsontext.AppendQuote(nil, block.id)
	buffer.WriteString(`{"type":"block","attrs":{"id":`)
	buffer.Write(id)
	buffer.WriteString(`,"type":"` + block.declared.Handle + `","data":{`)
	for index, field := range block.declared.Fields {
		if index > 0 {
			buffer.WriteByte(',')
		}
		buffer.WriteString(`"` + field.Name + `":`)
		value := block.data[field.Name]
		// A document is written byte for byte, which encoding it would not.
		if document, isDocument := value.(Document); isDocument {
			buffer.Write(document)
			continue
		}
		encoded, err := jsonv2.Marshal(storedValue(field, value))
		if err != nil {
			return fmt.Errorf("encoding %s: %w", field.Name, err)
		}
		buffer.Write(encoded)
	}
	buffer.WriteString("}}")
	writeMember(buffer, "marks", block.marks)
	if len(block.children) > 0 {
		buffer.WriteString(`,"content":`)
		if err := writeNodes(buffer, block.children); err != nil {
			return err
		}
	}
	buffer.WriteByte('}')

	return nil
}

// storedValue is a value in the form a write gives it, so it reads back.
func storedValue(field Field, value any) any {
	switch held := value.(type) {
	case time.Time:
		return formatMoment(held)
	case date.Date:
		return held.String()
	case Ref:
		if len(field.To) == 1 {
			return held.ID
		}
	case []Ref:
		items := make([]any, len(held))
		for index, ref := range held {
			items[index] = storedValue(field, ref)
		}

		return items
	}

	return value
}

// served is the content in a payload.
func (p *Page) served(locale string, embedded map[Ref]Payload, library Library) any {
	root := map[string]any{"type": "doc", "content": servedNodes(p.nodes, locale, embedded, library)}
	if p.attrs != nil {
		root["attrs"] = p.attrs
	}
	if p.marks != nil {
		root["marks"] = p.marks
	}

	return root
}

func servedNodes(nodes []pageNode, locale string, embedded map[Ref]Payload, library Library) []any {
	served := make([]any, len(nodes))
	for index, node := range nodes {
		block := node.block
		if block == nil {
			served[index] = node.text
			continue
		}
		data := make(map[string]any, len(block.declared.Fields))
		for _, field := range block.declared.Fields {
			data[field.Name] = field.servedValue(block.data[field.Name], locale, embedded, library)
		}
		answer := map[string]any{"type": "block", "attrs": map[string]any{"id": block.id, "type": block.declared.Handle, "data": data}}
		if block.marks != nil {
			answer["marks"] = block.marks
		}
		if len(block.children) > 0 {
			answer["content"] = servedNodes(block.children, locale, embedded, library)
		}
		served[index] = answer
	}

	return served
}

// readPage is a stored content read: the value as it is where it is no content
// of blocks, such as null, and null where what is stored is no document.
func (f Field) readPage(value any) any {
	document, held := value.(Document)
	if !held || !f.HoldsBlocks() {
		return value
	}
	page, err := f.page(document, stored)
	if err != nil {
		return nil
	}

	return page
}

// ReadBlocks reads the blocks of an entry's content in place, so that they are
// read once however often they are asked about.
func (t Type) ReadBlocks(entry Entry) {
	for _, field := range t.AllFields() {
		if field.HoldsBlocks() && entry.Values[field.Name] != nil {
			entry.Values[field.Name] = field.readPage(entry.Values[field.Name])
		}
	}
}

// Pointers is each value of the field that may point at an entry or a media
// item, with the field that says what it takes: the value itself, or for a
// content those of every block in it, at any depth.
func (f Field) Pointers(value any) iter.Seq2[Field, any] {
	return func(yield func(Field, any) bool) {
		if !f.HoldsBlocks() {
			yield(f, value)
			return
		}
		if page, read := f.readPage(value).(*Page); read {
			eachValue(page.nodes, yield)
		}
	}
}

func eachValue(nodes []pageNode, yield func(Field, any) bool) bool {
	for _, node := range nodes {
		if node.block == nil {
			continue
		}
		for _, field := range node.block.declared.Fields {
			if !yield(field, node.block.data[field.Name]) {
				return false
			}
		}
		if !eachValue(node.block.children, yield) {
			return false
		}
	}

	return true
}

// RepeatsAnID says a stored content has one id on two blocks, which was taken
// once and no write stores now.
func (f Field) RepeatsAnID(value any) bool {
	page, read := f.readPage(value).(*Page)

	return read && page.repeatsID
}

// comparableContent is a content as what it means, whatever the order of its
// members, the spaces between them and what a read leaves out.
func (f Field) comparableContent(value any) any {
	page, read := f.readPage(value).(*Page)
	if !read {
		return value
	}
	document, err := page.written()
	if err != nil {
		return value
	}
	meaning, err := decodedNode(document)
	if err != nil {
		return value
	}

	return meaning
}
