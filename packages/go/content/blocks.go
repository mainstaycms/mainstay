package content

import (
	"fmt"
	"reflect"
	"slices"

	"go.laravel.com/str"
)

// Block is a site block: a part of a page with fields of its own, held in the
// content of a type that names it, or in a block that does.
type Block struct {
	Handle string `json:"handle"`
	// Blocks are those it holds inside it, by handle, and Text says it holds
	// text among them.
	Blocks []string `json:"blocks,omitempty"`
	Text   bool     `json:"text,omitempty"`
	Fields []Field  `json:"fields"`
}

// BlockOptions is what a struct cannot say about its block.
type BlockOptions struct {
	Blocks []string
	Text   bool
}

// MustDeclareBlock reads a block off a struct as MustDeclare does a type. A
// block has no implicit field, and none of its fields is localized or internal,
// holds terms or is named id. A struct with no field is a block with none.
func MustDeclareBlock[T any](options BlockOptions) Block {
	structure := reflect.TypeFor[T]()
	block := Block{Handle: str.Snake(structure.Name()), Blocks: options.Blocks, Text: options.Text, Fields: []Field{}}
	for field := range structure.Fields() {
		block.Fields = append(block.Fields, declaredField(structure.Name(), field))
	}
	if err := block.validate(); err != nil {
		panic("content: " + err.Error())
	}

	return block
}

func (b Block) validate() error {
	if !handlePattern.MatchString(b.Handle) {
		return fmt.Errorf("block handle %q is not lower snake_case", b.Handle)
	}
	seen := map[string]bool{}
	for _, field := range b.Fields {
		where := fmt.Sprintf("block %s field %q", b.Handle, field.Name)
		switch {
		case !namePattern.MatchString(field.Name):
			return fmt.Errorf("%s is not camelCase", where)
		case field.Name == "id" || seen[field.Name]:
			return fmt.Errorf("%s is named id, or declared twice", where)
		case field.Localized || field.Internal:
			return fmt.Errorf("%s is localized or internal, and a block is translated and read whole", where)
		case field.Type == Terms:
			return fmt.Errorf("%s holds terms, which only an entry does", where)
		}
		if err := validateShape(where, field); err != nil {
			return err
		}
		seen[field.Name] = true
	}

	return nil
}

// Blocks is every block of a site, in declaration order.
type Blocks []Block

// NewBlocks collects declarations, and panics where two share a handle, or one
// holds or relates to what is not declared.
func NewBlocks(declared ...Block) Blocks {
	for index, block := range declared {
		if _, repeated := Blocks(declared[:index]).find(block.Handle); repeated {
			panic(fmt.Sprintf("content: block %s is declared twice", block.Handle))
		}
		if err := Blocks(declared).validateListed("block "+block.Handle, block.Blocks); err != nil {
			panic("content: " + err.Error())
		}
	}

	return declared
}

func (blocks Blocks) find(handle string) (Block, bool) {
	index := slices.IndexFunc(blocks, func(block Block) bool { return block.Handle == handle })
	if index < 0 {
		return Block{}, false
	}

	return blocks[index], true
}

func (blocks Blocks) validateListed(holder string, listed []string) error {
	for index, handle := range listed {
		if _, declared := blocks.find(handle); !declared || slices.Contains(listed[:index], handle) {
			return fmt.Errorf("%s holds %q, which is no block or is named twice", holder, handle)
		}
	}

	return nil
}

// WithBlocks are the types as they hold the site's blocks: each entry type that
// names some takes them in its content. It panics on a name no block has, and on
// a global or a taxonomy that names any.
func (types Types) WithBlocks(blocks Blocks) Types {
	for _, declared := range types {
		if len(declared.Blocks) > 0 && declared.Shape != "" {
			panic(fmt.Sprintf("content: %s names blocks, which only an entry type does", declared.Handle))
		}
		if err := blocks.validateListed("type "+declared.Handle, declared.Blocks); err != nil {
			panic("content: " + err.Error())
		}
	}
	for _, block := range blocks {
		if err := (Type{Handle: block.Handle, Fields: block.Fields}).validateTargets(types); err != nil {
			panic("content: block " + err.Error())
		}
	}

	return types.linked(blocks)
}

func (types Types) linked(blocks Blocks) Types {
	linked := slices.Clone(types)
	for index := range linked {
		linked[index].registry = blocks
	}

	return linked
}

// SiteBlocks is the blocks the types were given, named by one of them or not.
func (types Types) SiteBlocks() Blocks {
	if len(types) == 0 {
		return nil
	}

	return types[0].registry
}
