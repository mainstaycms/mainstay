package content

import (
	"fmt"
	"reflect"
	"strings"
	"time"

	"go.laravel.com/date"
	"go.laravel.com/str"
)

// Options is what a struct cannot say about its type.
type Options struct {
	Plural string
	// Public lets a caller without a token read the type.
	Public bool
}

// MustDeclare reads a content type off a struct: the struct's name gives the
// handle and label, and each field is one content field, named by its json tag.
// A pointer is optional. The Go type gives the field type: string is text,
// int and int64 integer, float64 number, bool boolean, date.Date date and
// time.Time moment. The tag cms:"textarea" makes a string unbounded,
// cms:"localized" keeps a value per locale, cms:"internal" shows it only to who
// may edit the type, and options:"a,b" makes a string a select. Every type has a title besides, so a struct declares none.
//
// It panics on a declaration no app could store, as the program is wrong.
func MustDeclare[T any](options Options) Type {
	structure := reflect.TypeFor[T]()
	declared := Type{
		Handle: str.Snake(structure.Name()),
		Label:  str.Headline(structure.Name()),
		Plural: options.Plural,
		Public: options.Public,
		Fields: []Field{},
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
	field.Type = fieldTypeOf(where, valueType)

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

	return field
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
	}

	panic(fmt.Sprintf("%s is a %s, which no field type holds", where, valueType))
}
