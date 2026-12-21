package content

import (
	"fmt"
	"reflect"
	"strconv"
	"strings"
	"time"

	"go.laravel.com/date"
	"go.laravel.com/str"
)

// Options is what a struct cannot say about its type.
type Options struct {
	// Plural names an entry type's capabilities; a global has none.
	Plural string
	// Public lets a caller without a token read the type.
	Public bool
	// Blocks are those an entry type's content takes at its top level, by the
	// handles of the site's blocks.
	Blocks []string
	// Route gives each entry a path per locale.
	Route Route
	// Heading makes the type one edited as a page: the admin lists it under
	// this heading and not under Content or Globals.
	Heading string
}

// MustDeclare reads a content type off a struct: the struct's name gives the
// handle and label, and each field is one content field, named by its json tag.
// A pointer is optional. The Go type gives the field type: string is text,
// int and int64 integer, float64 number, bool boolean, date.Date date,
// time.Time moment, Ref a relation to one entry and []Ref one to a list, whose
// to:"a,b" tag names the target types, and []Ref tagged of:"a" holds the terms
// of that taxonomy, and Document rich text. ImageID is an image, shown at the
// sizes of its sizes:"thumb:160x90,wide:300" tag, and FileID a document, of the
// extensions of its accept:"pdf,txt" tag or of any. The tag cms:"textarea" makes a string unbounded,
// cms:"localized" keeps a value per locale, cms:"internal" shows it only to who
// may edit the type, and options:"a,b" makes a string a select. The tags max:"8"
// on text, min:"1" and max:"10" on a number, and default:"..." say what a create
// holds a value to. An entry type has a title and content besides, so a struct
// declares neither.
//
// It panics on a declaration no app could store, as the program is wrong.
func MustDeclare[T any](options Options) Type {
	return mustDeclare[T](options, "")
}

// MustDeclareTaxonomy reads a taxonomy, an entry type whose entries are terms,
// off a struct as MustDeclare does. A field of another type holds its terms with
// []Ref and of:"<handle>".
func MustDeclareTaxonomy[T any](options Options) Type {
	return mustDeclare[T](options, Taxonomy)
}

// MustDeclareGlobal reads a global, a type with one record, off a struct as
// MustDeclare does an entry type. A global has no title and no plural.
func MustDeclareGlobal[T any](options Options) Type {
	return mustDeclare[T](options, Global)
}

func mustDeclare[T any](options Options, shape Shape) Type {
	structure := reflect.TypeFor[T]()
	declared := Type{
		Handle:  str.Snake(structure.Name()),
		Label:   str.Headline(structure.Name()),
		Shape:   shape,
		Plural:  options.Plural,
		Public:  options.Public,
		Fields:  []Field{},
		Route:   options.Route,
		Blocks:  options.Blocks,
		Heading: options.Heading,
	}

	for field := range structure.Fields() {
		declared.Fields = append(declared.Fields, declaredField(structure.Name(), field))
	}
	if err := declared.Validate(); err != nil {
		panic("content: " + err.Error())
	}

	return declared
}

func declaredField(structure string, source reflect.StructField) Field {
	where := fmt.Sprintf("content: %s.%s", structure, source.Name)

	name := source.Tag.Get("json")
	if !source.IsExported() || name == "" {
		panic(where + " needs to be exported and to have a json tag that names it")
	}

	valueType := source.Type
	field := Field{Name: name, Required: valueType.Kind() != reflect.Pointer}
	if !field.Required {
		valueType = valueType.Elem()
	}
	if valueType == reflect.TypeFor[[]Ref]() {
		field.Many, valueType = true, valueType.Elem()
	}
	field.Type = fieldTypeOf(where, valueType)
	if to, relates := source.Tag.Lookup("to"); relates {
		field.To = strings.Split(to, ",")
	}
	if of, holdsTerms := source.Tag.Lookup("of"); holdsTerms {
		if field.Type != Relation || !field.Many {
			panic(where + " holds terms, so it must be a []content.Ref")
		}
		field.Type, field.Of, field.Many = Terms, of, false
	}

	if sizes, declares := source.Tag.Lookup("sizes"); declares {
		field.Sizes = sizesOf(where, sizes)
	}
	if accept, declares := source.Tag.Lookup("accept"); declares {
		field.Accept = strings.Split(accept, ",")
	}

	if tag := source.Tag.Get("cms"); tag != "" {
		for _, flag := range strings.Split(tag, ",") {
			switch {
			case flag == "localized":
				field.Localized = true
			case flag == "internal":
				field.Internal = true
			case flag == "textarea" && field.Type == Text:
				field.Type = Textarea
			default:
				panic(fmt.Sprintf("%s has a cms tag %q it cannot take", where, flag))
			}
		}
	}
	if options, isSelect := source.Tag.Lookup("options"); isSelect {
		if field.Type != Text {
			panic(where + " has options, so it must be a plain string")
		}
		field.Type, field.Options = Select, strings.Split(options, ",")
	}
	field.Min = boundTag(where, source, "min")
	field.Max = boundTag(where, source, "max")
	if literal, declares := source.Tag.Lookup("default"); declares {
		field.Default = defaultOf(where, field.Type, literal)
	}

	return field
}

// sizesOf reads a sizes tag: name:width or name:widthxheight, comma separated.
func sizesOf(where, tag string) map[string][]int {
	sizes := map[string][]int{}
	for _, entry := range strings.Split(tag, ",") {
		name, measures, _ := strings.Cut(entry, ":")
		if _, twice := sizes[name]; twice {
			panic(fmt.Sprintf("%s declares the size %q twice", where, name))
		}
		for _, measure := range strings.Split(measures, "x") {
			length, err := strconv.Atoi(measure)
			if err != nil {
				panic(fmt.Sprintf("%s has a size %q that is not name:width or name:widthxheight", where, entry))
			}
			sizes[name] = append(sizes[name], length)
		}
	}

	return sizes
}

func boundTag(where string, source reflect.StructField, name string) *float64 {
	literal, declares := source.Tag.Lookup(name)
	if !declares {
		return nil
	}
	bound, err := strconv.ParseFloat(literal, 64)
	if err != nil {
		panic(fmt.Sprintf("%s has a %s %q that is no number", where, name, literal))
	}

	return &bound
}

func defaultOf(where string, fieldType FieldType, literal string) any {
	var value any = literal
	var err error
	switch fieldType {
	case Integer, Number:
		value, err = strconv.ParseFloat(literal, 64)
	case Boolean:
		value, err = strconv.ParseBool(literal)
	}
	if err != nil {
		panic(fmt.Sprintf("%s has a default %q it cannot take", where, literal))
	}

	return value
}

func fieldTypeOf(where string, valueType reflect.Type) FieldType {
	switch valueType {
	case reflect.TypeFor[string]():
		return Text
	case reflect.TypeFor[int](), reflect.TypeFor[int64]():
		return Integer
	case reflect.TypeFor[float64]():
		return Number
	case reflect.TypeFor[bool]():
		return Boolean
	case reflect.TypeFor[date.Date]():
		return Date
	case reflect.TypeFor[time.Time]():
		return Moment
	case reflect.TypeFor[Ref]():
		return Relation
	case reflect.TypeFor[Document]():
		return RichText
	case reflect.TypeFor[ImageID]():
		return Image
	case reflect.TypeFor[FileID]():
		return File
	}

	panic(fmt.Sprintf("%s is a %s, which no field type holds", where, valueType))
}
