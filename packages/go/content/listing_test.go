package content

import (
	"math"
	"reflect"
	"testing"
)

var articles = Type{
	Handle: "article",
	Label:  "Article",
	Fields: []Field{
		{Name: "views", Type: Integer, Required: true},
		{Name: "publishedAt", Type: Moment},
	},
}

func TestParseListingDefaults(t *testing.T) {
	listing, err := articles.ParseListing("", "", "", "")
	if err != nil {
		t.Fatal(err)
	}

	want := Listing{Page: 1, PerPage: DefaultPerPage}
	if !reflect.DeepEqual(listing, want) {
		t.Errorf("got %+v, want %+v", listing, want)
	}
}

func TestParseListingReadsPagingAndSort(t *testing.T) {
	listing, err := articles.ParseListing("3", "10", " -views , ,title ,", "")
	if err != nil {
		t.Fatal(err)
	}

	want := Listing{Page: 3, PerPage: 10, Sort: []SortKey{{"views", true}, {"title", false}}}
	if !reflect.DeepEqual(listing, want) {
		t.Errorf("got %+v, want %+v", listing, want)
	}
}

// The contract trims Unicode whitespace too: Laravel's TrimStrings has already
// stripped the query value before PHP's own trim runs.
func TestParseListingTrimsUnicodeWhitespace(t *testing.T) {
	for _, space := range []string{"\u00a0", "\u2003"} {
		listing, err := articles.ParseListing("", "", space+"-views"+space, "")
		if err != nil {
			t.Fatal(err)
		}

		if want := []SortKey{{"views", true}}; !reflect.DeepEqual(listing.Sort, want) {
			t.Errorf("got %+v, want %+v", listing.Sort, want)
		}
	}
}

func TestParseListingRefuses(t *testing.T) {
	refused := []struct{ name, page, perPage, sort string }{
		{"page zero", "0", "", ""},
		{"negative page", "-1", "", ""},
		{"fractional page", "1.5", "", ""},
		{"exponent page", "1e1", "", ""},
		{"word page", "abc", "", ""},
		{"page past int", "99999999999999999999", "", ""},
		{"perPage zero", "", "0", ""},
		{"perPage over the most", "", "101", ""},
		{"unknown key", "", "", "nope"},
		{"bare minus", "", "", "-"},
		{"wrong case", "", "", "Title"},
		{"payload key that is no field", "", "", "uri"},
		{"key twice", "", "", "title,-title"},
		{"id twice", "", "", "id,-id"},
	}

	for _, test := range refused {
		t.Run(test.name, func(t *testing.T) {
			if _, err := articles.ParseListing(test.page, test.perPage, test.sort, ""); err == nil {
				t.Error("want an error")
			}
		})
	}
}

func TestMetaCountsAnEmptyTypeAsOnePage(t *testing.T) {
	listing := Listing{Page: 1, PerPage: 15}

	cases := []struct{ total, lastPage int }{{0, 1}, {15, 1}, {16, 2}, {27, 2}}
	for _, test := range cases {
		if got := listing.Meta(test.total).LastPage; got != test.lastPage {
			t.Errorf("total %d: lastPage %d, want %d", test.total, got, test.lastPage)
		}
	}
}

func TestOrdersEndWithIDUnlessSortedByIt(t *testing.T) {
	byViews := articles.Orders([]SortKey{{"views", true}})
	if got := byViews[len(byViews)-1]; got != (Order{Table: "article", Column: "id"}) {
		t.Errorf("last order %+v, want the id tiebreak", got)
	}

	byID := articles.Orders([]SortKey{{"id", true}})
	if want := []Order{{Table: "article", Column: "id", Descending: true}}; !reflect.DeepEqual(byID, want) {
		t.Errorf("got %+v, want %+v", byID, want)
	}
}

func TestOrdersNameTheTableThatKeepsTheColumn(t *testing.T) {
	orders := articles.Orders([]SortKey{{"publishedAt", true}, {"title", false}})

	want := []Order{
		{Table: "article", Column: "published_at", Descending: true, Nullable: true},
		{Table: "article_locales", Column: "title"},
	}
	if !reflect.DeepEqual(orders[:2], want) {
		t.Errorf("got %+v, want %+v", orders[:2], want)
	}
}

func TestOffsetSaturatesRatherThanOverflowing(t *testing.T) {
	listing := Listing{Page: math.MaxInt, PerPage: 100}

	if got := listing.Offset(); got != math.MaxInt {
		t.Errorf("offset %d, want %d", got, math.MaxInt)
	}
}
