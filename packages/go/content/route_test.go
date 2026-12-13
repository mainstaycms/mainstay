package content_test

import (
	"testing"

	"mainstay/content"
)

func TestARouteIsRefusedWhereNoPathCouldBeBuilt(t *testing.T) {
	text := content.Field{Name: "slug", Type: content.Text, Required: true}
	declared := func(route string, field content.Field) content.Type {
		return content.Type{Handle: "page", Label: "Page", Plural: "pages", Fields: []content.Field{field}, Route: content.Route{Every: route}}
	}

	for _, route := range []string{"/", "/a-b/{slug}/{title}"} {
		if err := declared(route, text).Validate(); err != nil {
			t.Error(err)
		}
	}
	for _, route := range []string{"a", "/a/", "//a", "/A", "/{slug}-x", "/{missing}", "/{content}"} {
		if declared(route, text).Validate() == nil {
			t.Errorf("%q was taken", route)
		}
	}
	for _, field := range []content.Field{
		{Name: "slug", Type: content.Text},
		{Name: "slug", Type: content.Text, Required: true, Internal: true},
		{Name: "slug", Type: content.Integer, Required: true},
		{Name: "slug", Type: content.Select, Required: true, Options: []string{"Not A Slug"}},
	} {
		if declared("/{slug}", field).Validate() == nil {
			t.Errorf("%+v was taken", field)
		}
	}
}
