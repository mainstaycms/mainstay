package content

import (
	"math"
	"reflect"
	"strings"
	"testing"
	"time"

	"go.laravel.com/date"
)

var filterable = Type{
	Handle: "article",
	Label:  "Article",
	Fields: []Field{
		{Name: "views", Type: Integer, Required: true},
		{Name: "rating", Type: Number},
		{Name: "done", Type: Boolean},
		{Name: "day", Type: Date},
		{Name: "publishedAt", Type: Moment},
		{Name: "status", Type: Select, Required: true, Options: []string{"draft"}},
		{Name: "blurb", Type: Text},
	},
}

func conditionOn(column string, operator Operator, values ...any) []Condition {
	return []Condition{{Table: "article", Column: column, Operator: operator, Values: values}}
}

func TestWhereReadsValuesAsTheDatabaseComparesThem(t *testing.T) {
	second := time.Date(2026, 2, 1, 8, 30, 0, 0, time.UTC)
	day, err := date.Parse("2026-03-05")
	if err != nil {
		t.Fatal(err)
	}

	for where, want := range map[string][]Condition{
		`{"views":2.0e1}`:                       conditionOn("views", Equals, int64(20)),
		`{"views":-0.000e999999999999}`:         conditionOn("views", Equals, int64(0)),
		`{"views":9223372036854775807}`:         conditionOn("views", Equals, int64(9223372036854775807)),
		`{"views":-92233720368547758080e-1}`:    conditionOn("views", Equals, int64(-9223372036854775808)),
		`{"day":"2026-03-05T23:30:00.9-05:00"}`: conditionOn("day", Equals, day),

		`{"rating":{"<":9007199254740993}}`:     conditionOn("rating", LessOrEqual, float64(1<<53)),
		`{"rating":{"<":-9007199254740993}}`:    conditionOn("rating", LessOrEqual, float64(-1<<53-2)),
		`{"rating":{"<":18446744073709551615}}`: conditionOn("rating", LessOrEqual, math.Nextafter(1<<64, 0)),
		`{"rating":{"<":-9223372036854775808}}`: conditionOn("rating", Less, float64(-1<<63)),
		`{"rating":{"<":9007199254740993.0}}`:   conditionOn("rating", Less, float64(1<<53)),
		`{"rating":{"<":9007199254740993e0}}`:   conditionOn("rating", Less, float64(1<<53)),

		`{"publishedAt":"2026-02-01T09:30:00.000+01:00"}`: conditionOn("published_at", Equals, second),
		`{"publishedAt":"2026-02-01T08:30:00.5Z"}`:        conditionOn("published_at", In),
		`{"publishedAt":{"!=":"2026-02-01T08:30:00.5Z"}}`: conditionOn("published_at", IsNotNull),
		`{"publishedAt":{"<":"2026-02-01T08:30:00.5Z"}}`:  conditionOn("published_at", LessOrEqual, second),
		`{"publishedAt":{"<=":"2026-02-01T08:30:00.5Z"}}`: conditionOn("published_at", LessOrEqual, second),
		`{"publishedAt":{">":"2026-02-01T08:30:00.5Z"}}`:  conditionOn("published_at", Greater, second),
		// A digit past the ninth, where time.Time stops.
		`{"publishedAt":{">=":"2026-02-01T08:30:00.0000000001Z"}}`: conditionOn("published_at", Greater, second),
		`{"publishedAt":{"in":["2026-02-01T08:30:00.5Z"]}}`:        conditionOn("published_at", In),
		`{"publishedAt":{"not_in":["2026-02-01T08:30:00.5Z"]}}`:    conditionOn("published_at", IsNotNull),
		`{"publishedAt":{">":"9999-12-31T23:59:59-23:59"}}`:        conditionOn("published_at", Greater, lastSecond),
		"{\"blurb\":\"\ufffd\"}":                                   conditionOn("blurb", Equals, "\ufffd"),

		`{"views":{"not_in":[]}}`:     nil,
		`{"views":{"not_in":[null]}}`: conditionOn("views", NotIn, int64(0)),
		`{"done":{"not_in":[null]}}`:  conditionOn("done", IsNotNull),
		`{"blurb":"\u000b\u0000 "}`:   conditionOn("blurb", IsNull),
	} {
		got, err := filterable.parseWhere(where)
		if err != nil || !reflect.DeepEqual(got, want) {
			t.Errorf("%s: got %+v and %v, want %+v", where, got, err, want)
		}
	}
}

func TestWhereRefusesWhatIsNotOfTheKeysType(t *testing.T) {
	refused := map[string]string{
		"integer":  `"20" true 10.5 20.0000000000000000001 1e-1 9223372036854775808 1e19 1e400 1e99999999999999999999 -1e-99999999999999999999`,
		"number":   `"1.5" true 1e400 -1e400`,
		"boolean":  `0 1 "true" "no"`,
		"text":     `1 true "a\u0000b"`,
		"moment":   `1 true "" "tomorrow" "2026-3-5" "2026-02-30" "0000-00-00" "0999-12-31" "2026-02-01_08:30:00Z" "2026-02-01T08:30:00" "2026-02-01T08:30Z" "2026-02-01T8:30:00Z" "2026-02-01T24:00:00Z" "2026-02-01T23:59:60Z" "2026-02-01T08:30:00,5Z" "2026-02-01T08:30:00.Z" "2026-02-01T08:30:00+25:00" "2026-02-01T08:30:00+24:00" "2026-02-01T08:30:00+01:60" "2026-02-01T08:30:00+0100" "2026-02-01t08:30:00z" "2026-02-01T08:30:00Z\n" "+2026-02-01"`,
		"date":     `1 "" "2026-02-30" "2026-3-5" "2026-02-01T08:30:00" "2026-02-30T08:30:00Z"`,
		"idNumber": `"101" 1.5 true 9223372036854775808`,
	}
	keys := map[string][]string{
		"integer": {"views"}, "number": {"rating"}, "boolean": {"done"}, "text": {"blurb", "status", "title"},
		"moment": {"publishedAt", "createdAt", "updatedAt"}, "date": {"day"}, "idNumber": {"id"},
	}

	for kind, values := range refused {
		for _, key := range keys[kind] {
			for _, value := range strings.Fields(values) {
				for _, where := range []string{`{"` + key + `":` + value + `}`, `{"` + key + `":{"in":[null,` + value + `]}}`} {
					if got, err := filterable.parseWhere(where); err == nil {
						t.Errorf("%s: want an error, got %+v", where, got)
					}
				}
			}
		}
	}
	// Not a field of strings.Fields: it holds a space.
	if _, err := filterable.parseWhere(`{"publishedAt":"2026-02-01 08:30:00"}`); err == nil {
		t.Error("want an error for a date-time with a space")
	}
}

func TestWhereRefusesWhatItWouldOtherwiseDropOrRepair(t *testing.T) {
	for _, where := range []string{
		`[]`, `{} {}`, `{}x`, `{"views":1`, `{"views":1,}`, `{"views":1,"views":2}`, `{"views":{">":1,">":2}}`,
		`{"blurb":"` + "\xff" + `"}`, `{"blurb":"\ud800"}`, `{"views":{"in":1}}`, `{"views":{"in":null}}`,
		`{"views":{"in":[1`, `{"views":{">":0},"rating":{}}`, `{"views); drop table article; --":1}`,
		`{"views":{"= 1 or 1=1 --":1}}`, `{"article.views":1}`, `{"views->a":1}`, `{"blurb":{"<":" "}}`,
		strings.Repeat(`{"a":`, 20000), `{"views":` + strings.Repeat("[", 20000),
		`{"views":{"in":` + strings.Repeat("[", 20000) + `}}`,
	} {
		if got, err := filterable.parseWhere(where); err == nil {
			t.Errorf("%.80q: want an error, got %+v", where, got)
		}
	}
}

func TestWhereIsBounded(t *testing.T) {
	list := func(length int) string {
		return `{"views":{"in":[` + strings.TrimSuffix(strings.Repeat("1,", length), ",") + `]}}`
	}
	text := func(bytes int) string {
		return `{"blurb":"` + strings.Repeat("a", bytes-len(`{"blurb":""}`)) + `"}`
	}
	// Single values and nulls count with the elements of lists.
	besideOne := func(length int) string {
		return `{"rating":null,` + strings.TrimPrefix(list(length), "{")
	}

	for _, where := range []string{list(MaxWhereValues), besideOne(MaxWhereValues - 1), " " + text(MaxWhereBytes) + "\n"} {
		if _, err := filterable.parseWhere(where); err != nil {
			t.Errorf("%.40q at the limit: %v", where, err)
		}
	}
	for _, where := range []string{list(MaxWhereValues + 1), besideOne(MaxWhereValues), text(MaxWhereBytes + 1)} {
		if _, err := filterable.parseWhere(where); err == nil {
			t.Errorf("%.40q past the limit: want an error", where)
		}
	}

	// One key takes each operator once, so only a wide type reaches the cap.
	wide := Type{Handle: "wide"}
	var members []string
	for index := range MaxWhereConditions + 1 {
		name := "f" + strings.Repeat("a", index)
		wide.Fields = append(wide.Fields, Field{Name: name, Type: Boolean})
		members = append(members, `"`+name+`":true`)
	}
	if _, err := wide.parseWhere("{" + strings.Join(members[:MaxWhereConditions], ",") + "}"); err != nil {
		t.Error(err)
	}
	if _, err := wide.parseWhere("{" + strings.Join(members, ",") + "}"); err == nil {
		t.Error("want an error past the conditions cap")
	}
}
