package mcp

import (
	"encoding/json/jsontext"
	"encoding/json/v2"
	"fmt"
	"slices"
	"strconv"
	"strings"

	"mainstay/content"
)

// kind is the JSON type an argument has.
type kind string

const (
	kindString  kind = "string"
	kindInteger kind = "integer"
	kindObject  kind = "object"
	kindArray   kind = "array"
)

// arguments is what a call sent, each one as sent. Absent and null are the same
// thing: not given.
type arguments map[string]jsontext.Value

func readArguments(raw jsontext.Value) (arguments, error) {
	given := arguments{}
	if len(raw) == 0 {
		return given, nil
	}
	if err := json.Unmarshal(raw, &given, jsontext.AllowDuplicateNames(true)); err != nil {
		return nil, err
	}
	for name, value := range given {
		if value.Kind() == 'n' {
			delete(given, name)
		}
	}

	return given, nil
}

// refusals is a line `<argument>: <message>` for each argument of the tool that
// is missing or of another JSON type, in the order the tool lists them.
func (a arguments) refusals(taken []argument) []string {
	var lines []string
	for _, argument := range taken {
		value, given := a[argument.name]
		switch {
		case !given && argument.required:
			lines = append(lines, fmt.Sprintf("%s: The %s field is required.", argument.name, argument.name))
		case given && !argument.kind.holds(value):
			lines = append(lines, fmt.Sprintf("%s: The %s field must be %s.", argument.name, argument.name, argument.kind.described()))
		}
	}

	return lines
}

func (k kind) holds(value jsontext.Value) bool {
	switch k {
	case kindString:
		return value.Kind() == '"'
	case kindObject:
		return value.Kind() == '{'
	case kindArray:
		// Decoded as strings, a null would pass for an empty one.
		var items []jsontext.Value
		if value.Kind() != '[' || json.Unmarshal(value, &items, jsontext.AllowDuplicateNames(true)) != nil {
			return false
		}

		return !slices.ContainsFunc(items, func(item jsontext.Value) bool { return item.Kind() != '"' })
	case kindInteger:
		_, whole := content.WholeNumber(string(value))

		return value.Kind() == '0' && whole
	}

	return false
}

func (k kind) described() string {
	switch k {
	case kindInteger:
		return "an integer"
	case kindArray:
		return "an array of strings"
	}

	return "a " + string(k)
}

func (a arguments) has(name string) bool { _, given := a[name]; return given }

// text is a string argument as it was sent, or "".
func (a arguments) text(name string) string {
	var text string
	if value, given := a[name]; given {
		_ = json.Unmarshal(value, &text)
	}

	return text
}

// integer is an integer argument as digits, or "".
func (a arguments) integer(name string) string {
	value, given := a[name]
	if !given {
		return ""
	}
	whole, _ := content.WholeNumber(string(value))

	return strconv.FormatInt(whole, 10)
}

// list is the strings of an array argument, which the query string joins with
// commas; an element that is no string makes it none.
func (a arguments) list(name string) (string, bool) {
	var items []string
	if err := json.Unmarshal(a[name], &items, jsontext.AllowDuplicateNames(true)); err != nil {
		return "", false
	}

	return strings.Join(items, ","), true
}
