package feature_test

import (
	"fmt"
	"net/url"
	"slices"
	"strings"
	"testing"

	"go.laravel.com/db"

	"mainstay/content"
)

// What the contract suite leaves to each app, and what only a database can say:
// that no value the parser lets through is one it fails on.
func TestWhereComparesInTheDatabase(t *testing.T) {
	client := seededClient(t)

	longList := strings.Repeat("7,", content.MaxWhereValues-1) + "9"
	for where, want := range map[string][]string{
		`{"at":"2026-02-01T08:30:00.5Z"}`:                    {},
		`{"at":{"<":"2026-02-01T08:30:00.5Z"}}`:              {"zed"},
		`{"at":{">=":"2026-02-01T08:30:00.000000001Z"}}`:     {"alpha"},
		`{"at":{"not_in":["2026-02-01T08:30:00.5Z"]}}`:       {"zed", "alpha"},
		`{"at":{"<=":"9999-12-31T23:00:00-05:00"}}`:          {"zed", "alpha"},
		`{"at":{">":"1000-01-01T00:00:00+23:59"}}`:           {"zed", "alpha"},
		`{"day":{">":"1000-01-01","<=":"9999-12-31"}}`:       {"zed", "alpha"},
		`{"createdAt":{">":"2026-01-01T09:00:00.999Z"}}`:     {"alpha"},
		`{"id":{">":-9223372036854775808}}`:                  {"zed", "mïke", "alpha"},
		`{"id":-1}`:                                          {},
		`{"id":{"in":[-1,102]}}`:                             {"mïke"},
		`{"id":{"<":9223372036854775807}}`:                   {"zed", "mïke", "alpha"},
		`{"views":{"<":9223372036854775807,">":-1e18}}`:      {"zed", "mïke", "alpha"},
		`{"rating":{"<":1.7976931348623157e308}}`:            {"zed", "alpha"},
		`{"rating":{"not_in":[1,null]}}`:                     {"zed"},
		`{"done":{"in":[false,null]}}`:                       {"mïke", "alpha"},
		`{"status":"` + strings.Repeat("x", 5000) + `"}`:     {},
		"{\"title\":\"\ufffd\"}":                             {},
		`{"title":"zed' or '1'='1"}`:                         {},
		`{"title":"🎈\\'; drop table article; --"}`:           {},
		`{"body":"` + strings.Repeat("é", 8000) + `"}`:       {},
		`{"body":{"!=":"` + strings.Repeat("a", 300) + `"}}`: {"zed"},
		`{"views":{"in":[` + longList + `]}}`:                {"mïke"},
		`{"title":{"not_in":[` + strings.Repeat(`"zed",`, content.MaxWhereValues-1) + `"mïke"]}}`: {"alpha"},
	} {
		body := client.GetJSON(apiRoot + "/entries/article?where=" + url.QueryEscape(where)).AssertOK().Body
		if got := titlesOf(t, []byte(body)); fmt.Sprint(got) != fmt.Sprint(want) {
			t.Errorf("%.80s: got %v, want %v", where, got, want)
		}
	}
}

func TestWhereRefusesWithAMessage(t *testing.T) {
	client := seededClient(t)

	for _, query := range []string{
		url.QueryEscape(`{"views":"5"}`),
		url.QueryEscape(`{"at":"tomorrow"}`),
		url.QueryEscape(`{"views":10.5}`),
		url.QueryEscape(`{"title":"` + strings.Repeat("a", content.MaxWhereBytes) + `"}`),
		url.QueryEscape(`{"views":{"in":[` + strings.Repeat("1,", content.MaxWhereValues) + `1]}}`),
		url.QueryEscape(strings.Repeat("[", 60000)),
		"%ff",
		"%7B%22title%22%3A%22%FF%22%7D",
		"%7B%7D&where=%7B%7D",
		"&where[views]=0",
		"&where%5B%5D=",
		"&where" + strings.Repeat("[a]", 100) + "=1",
		"%zz",
		`{"views":1};`,
	} {
		client.GetJSON(apiRoot + "/entries/article?where=" + query).AssertStatus(422).AssertJSONStructure([]string{"message"})
	}
}

func TestWhereComparesAWholeNumberExactlyWithAStoredDouble(t *testing.T) {
	client := seededClient(t)

	operators := []content.Operator{"=", "!=", "<", "<=", ">", ">=", "in", "not_in"}
	below := []content.Operator{"!=", "<", "<=", "not_in"}
	same := []content.Operator{"=", "<=", ">=", "in"}
	above := []content.Operator{"!=", ">", ">=", "not_in"}

	for _, compared := range []struct {
		stored  float64
		operand string
		met     []content.Operator
	}{
		{1 << 53, "9007199254740993", below},
		{1<<53 + 2, "9007199254740993", above},
		{-1 << 53, "-9007199254740993", above},
		{1 << 63, "9223372036854775807", above},
		{-1 << 63, "-9223372036854775808", same},
		{-1 << 63, "-9223372036854775807", below},
		{1 << 64, "18446744073709551615", above},
		{1 << 53, "9007199254740993.0", same},
		{0.30000000000000004, "0.30000000000000004", same},
	} {
		if _, err := db.Table("article").Where("id", "=", 101).Update(client.Context(), db.Values{"rating": compared.stored}); err != nil {
			t.Fatal(err)
		}

		for _, operator := range operators {
			operand := compared.operand
			if operator == content.In || operator == content.NotIn {
				operand = "[" + operand + "]"
			}
			where := fmt.Sprintf(`{"id":101,"rating":{%q:%s}}`, operator, operand)
			want := []string{}
			if slices.Contains(compared.met, operator) {
				want = []string{"zed"}
			}

			body := client.GetJSON(apiRoot + "/entries/article?where=" + url.QueryEscape(where)).AssertOK().Body
			if got := titlesOf(t, []byte(body)); fmt.Sprint(got) != fmt.Sprint(want) {
				t.Errorf("%g where %s: got %v, want %v", compared.stored, where, got, want)
			}
		}
	}
}
