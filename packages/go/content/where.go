package content

import (
	"encoding/json"
	"encoding/json/jsontext"
	"errors"
	"fmt"
	"io"
	"math"
	"math/big"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"time"

	"go.laravel.com/date"
)

// The contract's limits on a where. Each database caps the parameters and the
// expression depth of one statement, which these stay far below.
const (
	MaxWhereBytes      = 16 << 10
	MaxWhereConditions = 100
	MaxWhereValues     = 1000
)

type Operator string

const (
	Equals         Operator = "="
	NotEquals      Operator = "!="
	Less           Operator = "<"
	LessOrEqual    Operator = "<="
	Greater        Operator = ">"
	GreaterOrEqual Operator = ">="
	In             Operator = "in"
	NotIn          Operator = "not_in"
	// A request asks about null by value; no operator of its own names these.
	IsNull    Operator = "is null"
	IsNotNull Operator = "is not null"
	// What = and in ask of a terms field: whether its list holds one of the
	// values, as a term that is not trashed.
	Holds Operator = "holds"
)

var requestOperators = []Operator{Equals, NotEquals, Less, LessOrEqual, Greater, GreaterOrEqual, In, NotIn}

// Ids have no order worth asking about.
var relationOperators = []Operator{Equals, NotEquals, In, NotIn}

var termOperators = []Operator{Equals, In}

// Condition is one test every listed entry passes. Its names come from the
// declaration, never from the request, and its values are for binding.
type Condition struct {
	Table, Column string
	Operator      Operator
	// Values is the one value of a comparison, or the list of In (where an
	// empty one matches nothing) and NotIn (never empty).
	Values []any
	// OrNull has In match null as well.
	OrNull bool
	// Taxonomy is the one whose terms Holds asks about.
	Taxonomy string
}

// operand is one value of a where, as the database compares it.
type operand struct {
	// value is nil for null.
	value any
	// justAfter puts what was asked for between value and the next value the
	// column can store, so none is equal to it: a fraction of a second, or a
	// whole number that no double is.
	justAfter bool
}

// whereKey is a name a condition may carry.
type whereKey struct {
	Order
	field Field
	// stamp marks id, createdAt and updatedAt, which have no empty value.
	stamp bool
}

type whereParser struct {
	declared   Type
	json       *jsontext.Decoder
	conditions []Condition
	operators  int
	values     int
}

var errNotJSON = errors.New("where is not valid JSON, or names a key twice")

// parseWhere reads the raw where query value. The decoder refuses what
// encoding/json would quietly repair or drop: invalid UTF-8, a lone surrogate
// and a repeated name.
func (t Type) parseWhere(raw string) ([]Condition, error) {
	raw = Trimmed(raw)
	if raw == "" {
		return nil, nil
	}
	if len(raw) > MaxWhereBytes {
		return nil, fmt.Errorf("where is longer than %d bytes", MaxWhereBytes)
	}

	parser := &whereParser{declared: t, json: jsontext.NewDecoder(strings.NewReader(raw))}
	if parser.json.PeekKind() != '{' {
		return nil, errors.New("where must be a JSON object")
	}
	if err := parser.members(parser.key); err != nil {
		return nil, err
	}
	if _, err := parser.json.ReadToken(); err != io.EOF {
		return nil, errNotJSON
	}

	return parser.conditions, nil
}

// members reads an object, handing each name to read, which reads its value.
func (p *whereParser) members(read func(name string) error) error {
	if _, err := p.json.ReadToken(); err != nil {
		return errNotJSON
	}
	for p.json.PeekKind() != '}' {
		name, err := p.json.ReadToken()
		if err != nil {
			return errNotJSON
		}
		if err := read(name.String()); err != nil {
			return err
		}
	}
	if _, err := p.json.ReadToken(); err != nil {
		return errNotJSON
	}

	return nil
}

func (p *whereParser) key(name string) error {
	field, declared := p.declared.Field(name)
	if !p.declared.isKey(name) || declared && (field.Type == RichText || field.Type == Relation && !field.IsSingleID()) {
		return fmt.Errorf("cannot filter by %q", name)
	}
	key := whereKey{Order: p.declared.order(SortKey{Name: name}), field: field, stamp: !declared}
	if key.stamp {
		key.field = Field{Name: name, Type: Moment, Required: true}
		if name == IDKey {
			key.field.Type = Integer
		}
	}

	switch p.json.PeekKind() {
	case '[':
		return fmt.Errorf(`%s takes a value or an object of operators, so write {"in": [...]} for a list`, name)
	case '{':
		before := p.operators
		if err := p.members(func(operator string) error { return p.condition(key, Operator(operator)) }); err != nil {
			return err
		}
		if p.operators == before {
			return fmt.Errorf("%s has an empty object for a condition", name)
		}

		return nil
	}

	return p.condition(key, Equals)
}

func (p *whereParser) condition(key whereKey, operator Operator) error {
	if !slices.Contains(requestOperators, operator) {
		return fmt.Errorf("there is no operator %q", operator)
	}
	if (key.field.Type == Relation || key.field.IsMedia()) && !slices.Contains(relationOperators, operator) {
		return fmt.Errorf("%s is a relation, which %q does not compare", key.field.Name, operator)
	}
	if key.field.Type == Terms && !slices.Contains(termOperators, operator) {
		return fmt.Errorf("%s holds terms, which only = and in ask about", key.field.Name)
	}
	if p.operators++; p.operators > MaxWhereConditions {
		return fmt.Errorf("where holds more than %d conditions", MaxWhereConditions)
	}
	if operator == In || operator == NotIn {
		return p.list(key, operator)
	}

	compared, sentNull, err := p.operand(key)
	if err != nil {
		return err
	}
	ordering := operator != Equals && operator != NotEquals
	if ordering && (sentNull || compared.value == nil) {
		return fmt.Errorf("%s %s cannot compare with null", key.field.Name, operator)
	}

	switch {
	case compared.value == nil && operator == Equals:
		p.add(key, IsNull)
	case compared.value == nil, compared.justAfter && operator == NotEquals:
		p.add(key, IsNotNull)
	case compared.justAfter && operator == Equals:
		p.add(key, In)
	case compared.justAfter && (operator == Less || operator == LessOrEqual):
		p.add(key, LessOrEqual, compared.value)
	case compared.justAfter:
		p.add(key, Greater, compared.value)
	default:
		p.add(key, operator, compared.value)
	}

	return nil
}

func (p *whereParser) list(key whereKey, operator Operator) error {
	if p.json.PeekKind() != '[' {
		return fmt.Errorf("%s %s takes a list", key.field.Name, operator)
	}
	if _, err := p.json.ReadToken(); err != nil {
		return errNotJSON
	}

	var values []any
	length, hasNull := 0, false
	for ; p.json.PeekKind() != ']'; length++ {
		compared, _, err := p.operand(key)
		if err != nil {
			return err
		}
		switch {
		case compared.value == nil:
			hasNull = true
		case !compared.justAfter:
			values = append(values, compared.value)
		}
	}
	if _, err := p.json.ReadToken(); err != nil {
		return errNotJSON
	}

	switch {
	case operator == In && hasNull && len(values) == 0:
		p.add(key, IsNull)
	case operator == In:
		p.add(key, In, values...)
		p.conditions[len(p.conditions)-1].OrNull = hasNull
	case length == 0:
		// not_in nothing leaves every entry in, null ones included.
	case len(values) == 0:
		p.add(key, IsNotNull)
	default:
		p.add(key, NotIn, values...)
	}

	return nil
}

func (p *whereParser) add(key whereKey, operator Operator, values ...any) {
	condition := Condition{Table: key.Table, Column: key.Column, Operator: operator, Values: values}
	if key.field.Type == Terms {
		condition.Operator, condition.Taxonomy = Holds, key.field.Of
	}
	p.conditions = append(p.conditions, condition)
}

// operand reads where one value belongs, and says whether it was sent as null,
// which on a required field reads as its empty value.
func (p *whereParser) operand(key whereKey) (operand, bool, error) {
	if kind := p.json.PeekKind(); kind == '{' || kind == '[' {
		return operand{}, false, fmt.Errorf("%s takes one value here, not a list or an object", key.field.Name)
	}
	if p.values++; p.values > MaxWhereValues {
		return operand{}, false, fmt.Errorf("where holds more than %d values", MaxWhereValues)
	}
	raw, err := p.json.ReadValue()
	if err != nil {
		return operand{}, false, errNotJSON
	}
	// A term is asked for by its id: null stands for no empty value there.
	if raw.Kind() == 'n' && key.field.Type != Terms {
		return operand{value: key.emptyValue()}, true, nil
	}

	read, err := key.read(raw)
	if err != nil {
		return operand{}, false, fmt.Errorf("%s %w", key.field.Name, err)
	}

	return read, false, nil
}

// emptyValue is what null asks for: null itself, except on a required field
// that a write leaving it unset would still fill.
func (k whereKey) emptyValue() any {
	if !k.field.Required || k.stamp {
		return nil
	}

	switch k.field.Type {
	case Boolean:
		return false
	case Integer:
		return int64(0)
	case Number:
		return float64(0)
	case Text, Textarea:
		return ""
	}

	return nil
}

// read is a value that is not null, of the JSON type of the key.
func (k whereKey) read(raw jsontext.Value) (operand, error) {
	switch k.field.Type {
	case Text, Textarea, Select:
		return k.readText(raw)
	case Boolean:
		value, err := decodeBoolean(json.RawMessage(raw))

		return operand{value: value}, err
	case Integer, Number:
		return readNumber(raw, k.field.Type)
	case Date, Moment:
		return readTime(raw, k.field.Type)
	case Relation, Terms, Image, File:
		id, err := targetID(raw)

		return operand{value: id}, err
	}

	return operand{}, fmt.Errorf("has unknown type %q", k.field.Type)
}

// The characters of PHP's trim, which the contract calls blank.
const blankCharacters = " \t\n\r\x00\x0B"

func (k whereKey) readText(raw jsontext.Value) (operand, error) {
	text, err := unquote(raw)
	if err != nil {
		return operand{}, err
	}
	if strings.Trim(text, blankCharacters) == "" {
		if !k.field.Required {
			return operand{}, nil
		}
		text = ""
	}
	if strings.ContainsRune(text, 0) {
		return operand{}, errors.New("holds a NUL byte, which no stored text does")
	}

	return operand{value: text}, nil
}

func unquote(raw jsontext.Value) (string, error) {
	if raw.Kind() != '"' {
		return "", errors.New("takes a string")
	}
	text, err := jsontext.AppendUnquote(nil, raw)

	return string(text), err
}

func readNumber(raw jsontext.Value, fieldType FieldType) (operand, error) {
	if raw.Kind() != '0' {
		return operand{}, errors.New("takes a number")
	}
	if fieldType == Integer {
		value, err := wholeValue(string(raw))

		return operand{value: value}, err
	}
	value, err := decodeFinite(json.RawMessage(raw))
	if err != nil {
		return operand{}, errors.New("takes a finite number")
	}

	return doubleOperand(string(raw), value), nil
}

// doubleOperand compares a whole number as written, which past 2^53 can fall
// between two doubles. One written with a point or exponent is the nearest double.
func doubleOperand(literal string, nearest float64) operand {
	whole, isWhole := new(big.Int).SetString(literal, 10)
	if !isWhole {
		return operand{value: nearest}
	}

	switch big.NewFloat(nearest).Cmp(new(big.Float).SetInt(whole)) {
	case -1:
		return operand{value: nearest, justAfter: true}
	case 1:
		return operand{value: math.Nextafter(nearest, math.Inf(-1)), justAfter: true}
	}

	return operand{value: nearest}
}

var errOutOfRange = errors.New("is out of range")

// WholeNumber is the integer a JSON number literal stands for, as written: 5,
// 5.0 and 5e0 are 5, and 5.5 and a number past 64 bits are none.
func WholeNumber(literal string) (int64, bool) {
	whole, err := wholeValue(literal)

	return whole, err == nil
}

// wholeValue reads a JSON number exactly. Through a float64,
// 20.0000000000000000001 would pass for 20.
func wholeValue(literal string) (int64, error) {
	mantissa, exponent := literal, "0"
	if at := strings.IndexAny(literal, "eE"); at >= 0 {
		mantissa, exponent = literal[:at], literal[at+1:]
	}
	unsigned, negative := strings.CutPrefix(mantissa, "-")
	integral, fraction, _ := strings.Cut(unsigned, ".")

	digits := strings.TrimLeft(integral+fraction, "0")
	if digits == "" {
		return 0, nil
	}
	shift, err := strconv.Atoi(exponent)
	// Far past any literal a request can hold, and far from overflowing below.
	if err != nil || shift > math.MaxInt32 || shift < -math.MaxInt32 {
		return 0, errOutOfRange
	}
	significant := strings.TrimRight(digits, "0")
	zeros := shift - len(fraction) + len(digits) - len(significant)
	if zeros < 0 {
		return 0, errors.New("takes a whole number")
	}
	// An int64 has at most 19 digits.
	if len(significant)+zeros > 19 {
		return 0, errOutOfRange
	}

	whole := significant + strings.Repeat("0", zeros)
	if negative {
		whole = "-" + whole
	}
	value, err := strconv.ParseInt(whole, 10, 64)
	if err != nil {
		return 0, errOutOfRange
	}

	return value, nil
}

// A day, or an RFC 3339 date-time. time.Parse alone takes more than these.
var dayOrDateTime = regexp.MustCompile(`^([0-9]{4}-[0-9]{2}-[0-9]{2})` +
	`(?:T((?:[01][0-9]|2[0-3]):[0-5][0-9]:[0-5][0-9])(\.[0-9]+)?(Z|[+-](?:[01][0-9]|2[0-3]):[0-5][0-9]))?$`)

// MySQL's date range starts here.
const earliestDay = "1000-01-01"

// An offset can carry an instant past the last second the databases hold.
var lastSecond = time.Date(9999, 12, 31, 23, 59, 59, 0, time.UTC)

// readTime takes a date by the day as written, and a moment as the instant
// named, a day being its midnight UTC.
func readTime(raw jsontext.Value, fieldType FieldType) (operand, error) {
	text, err := unquote(raw)
	if err != nil {
		return operand{}, errNotATime
	}
	day, instant, cutFraction, err := parseTime(text)
	if err != nil {
		return operand{}, err
	}
	if fieldType == Date {
		value, err := date.Parse(day)

		return operand{value: value}, err
	}
	if instant.After(lastSecond) {
		return operand{value: lastSecond, justAfter: true}, nil
	}

	return operand{value: instant, justAfter: cutFraction}, nil
}

var errNotATime = errors.New("takes a YYYY-MM-DD day or an RFC 3339 date-time, from the year 1000 on")

// parseTime reads a day or an RFC 3339 date-time: the day as written, the
// instant named in UTC to the second (a day being its midnight), and whether a
// fraction of a second was cut off it.
func parseTime(text string) (string, time.Time, bool, error) {
	parts := dayOrDateTime.FindStringSubmatch(text)
	if parts == nil || parts[1] < earliestDay {
		return "", time.Time{}, false, errNotATime
	}
	day, clock, fraction, zone := parts[1], parts[2], parts[3], parts[4]

	instant, err := time.Parse(time.DateOnly, day)
	if err == nil && clock != "" {
		instant, err = time.Parse(time.RFC3339, day+"T"+clock+zone)
	}
	if err != nil {
		return "", time.Time{}, false, errNotATime
	}

	return day, instant.UTC(), strings.Trim(fraction, ".0") != "", nil
}
