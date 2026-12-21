package navigation_test

import (
	"slices"
	"testing"

	"mainstay/access"
	"mainstay/content"
	"mainstay/navigation"
)

type Article struct{}
type BlogPost struct{}
type Person struct{}
type Banner struct{}
type Tag struct{}
type Showcase struct{}
type Landing struct{}

var types = content.NewTypes(
	content.MustDeclare[Person](content.Options{Plural: "people"}),
	content.MustDeclare[BlogPost](content.Options{Plural: "blog_posts"}),
	content.MustDeclareGlobal[Banner](content.Options{}),
	content.MustDeclareTaxonomy[Tag](content.Options{Plural: "tags"}),
	content.MustDeclare[Article](content.Options{Plural: "articles"}),
	content.MustDeclare[Showcase](content.Options{Plural: "showcases", Heading: "Showcases"}),
	content.MustDeclare[Landing](content.Options{Plural: "landings", Heading: "Showcases"}),
)

func labels(groups []navigation.Group) map[string][]string {
	found := map[string][]string{}
	for _, group := range groups {
		for _, item := range group.Items {
			found[group.Name] = append(found[group.Name], item.Label)
		}
	}

	return found
}

func TestAnAdministratorIsOfferedEveryGroupInOrder(t *testing.T) {
	menu := navigation.Of(types, access.Account{Role: []string{"*"}}, "/admin", "/admin")

	var names []string
	for _, group := range menu.Groups {
		names = append(names, group.Name)
	}
	if want := []string{"", "Content", "", "Globals", "Showcases", "", ""}; !slices.Equal(names, want) {
		t.Fatalf("groups %q, want %q", names, want)
	}
	found := labels(menu.Groups)
	if want := []string{"Articles", "Blog Posts", "People", "Tags"}; !slices.Equal(found["Content"], want) {
		t.Errorf("content %q, want %q", found["Content"], want)
	}
	if want := []string{"Landings", "Showcases"}; !slices.Equal(found["Showcases"], want) {
		t.Errorf("a type edited as a page is under its heading in order of label, not under Content: %q", found["Showcases"])
	}
}

func TestWhatAnAccountMayNotWorkInIsLeftOut(t *testing.T) {
	for name, test := range map[string]struct {
		holds access.Account
		want  map[string][]string
	}{
		"nothing":        {access.Account{}, map[string][]string{"": {"Dashboard", "Media"}}},
		"a type's own":   {access.Account{Role: []string{"edit_articles"}}, map[string][]string{"": {"Dashboard", "Media"}, "Content": {"Articles"}}},
		"a grant":        {access.Account{Grants: []string{"edit_people"}}, map[string][]string{"": {"Dashboard", "Media"}, "Content": {"People"}}},
		"every entry":    {access.Account{Role: []string{"edit_entries"}}, map[string][]string{"": {"Dashboard", "Media"}, "Content": {"Articles", "Blog Posts", "People"}, "Showcases": {"Landings", "Showcases"}}},
		"a taxonomy":     {access.Account{Role: []string{"manage_tags"}}, map[string][]string{"": {"Dashboard", "Media"}, "Content": {"Tags"}}},
		"a global":       {access.Account{Role: []string{"edit_banner"}}, map[string][]string{"": {"Dashboard", "Media"}, "Globals": {"Banner"}}},
		"settings":       {access.Account{Role: []string{"manage_settings"}}, map[string][]string{"": {"Dashboard", "Media", "Settings"}}},
		"accounts":       {access.Account{Role: []string{"manage_users"}}, map[string][]string{"": {"Dashboard", "Media", "Users", "Roles"}}},
		"a denial first": {access.Account{Role: []string{"*"}, Denials: []string{"edit_blog_posts", "manage_settings", "edit_showcases"}}, nil},
	} {
		t.Run(name, func(t *testing.T) {
			found := labels(navigation.Of(types, test.holds, "/admin", "/admin").Groups)
			if test.want == nil {
				if slices.Contains(found["Content"], "Blog Posts") || slices.Contains(found[""], "Settings") || slices.Contains(found["Showcases"], "Showcases") {
					t.Fatalf("a denial did not beat the role's *: %v", found)
				}

				return
			}
			for group, items := range test.want {
				if !slices.Equal(found[group], items) {
					t.Errorf("%q: %q, want %q", group, found[group], items)
				}
			}
			if len(found) != len(test.want) {
				t.Errorf("groups %v, want only %v", found, test.want)
			}
		})
	}
}

func TestTheCurrentItemIsTheLongestPathTheRequestIsAtOrUnder(t *testing.T) {
	editor := access.Account{Role: []string{"edit_entries", "manage_settings"}}
	for path, want := range map[string]string{
		"/admin": "Dashboard", "/admin/": "Dashboard", "/admin//": "Dashboard",
		"/admin/article": "Articles", "/admin/blog_post/7": "Blog Posts", "/admin/blog_posts": "",
		"/admin/settings": "Settings", "/admin/settings/more": "Settings", "/admin/settingsx": "",
		"/admin/account": "", "/admin/media": "Media",
	} {
		var current []string
		for _, group := range navigation.Of(types, editor, "/admin", path).Groups {
			for _, item := range group.Items {
				if item.Current {
					current = append(current, item.Label)
				}
			}
		}
		if want == "" && len(current) != 0 || want != "" && !slices.Equal(current, []string{want}) {
			t.Errorf("%s: current %q, want %q", path, current, want)
		}
	}
}

func TestTheCommandsAreTheNavigationThenANewOneOfEachTypeWorkedIn(t *testing.T) {
	menu := navigation.Of(types, access.Account{Role: []string{"*"}}, "/admin", "/admin")

	var ids []string
	for _, command := range menu.Commands {
		ids = append(ids, command.ID)
	}
	if !slices.Contains(ids, "/admin/settings") || !slices.Contains(ids, "/admin") {
		t.Errorf("a command to go to each item is missing: %q", ids)
	}
	created := menu.Commands[len(menu.Commands)-6:]
	want := []navigation.Command{
		{ID: "new-person", Label: "New person", Group: "Create", Href: "/admin/person/new"},
		{ID: "new-blog_post", Label: "New blog post", Group: "Create", Href: "/admin/blog_post/new"},
	}
	if !slices.Equal(created[:2], want) {
		t.Errorf("new entries %+v, want to begin with %+v", created, want)
	}
	for _, command := range menu.Commands {
		if command.ID == "new-banner" {
			t.Error("a global has no new entry")
		}
	}
	if len(slices.Compact(slices.Sorted(slices.Values(ids)))) != len(ids) {
		t.Errorf("ids are not unique: %q", ids)
	}
}
