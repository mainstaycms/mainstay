// Package navigation is what the admin offers an account: the groups of its
// sidebar and the commands of its command centre (contract/admin-frame.md,
// "The navigation"). It decides from the declared types and the account's
// holdings alone, and does no I/O.
package navigation

import (
	"sort"
	"strings"

	"mainstay/access"
	"mainstay/content"
)

// Item is one link of the sidebar.
type Item struct {
	Label, Href string
	Current     bool
	// Icon is the shapes inside the 16-unit box the frame draws beside the
	// label, as PHP's navigation draws one beside each.
	Icon string
}

const (
	dashboardIcon = `<path d="M3.25 1.75h9.5a1.5 1.5 0 0 1 1.5 1.5v9.5a1.5 1.5 0 0 1-1.5 1.5h-9.5a1.5 1.5 0 0 1-1.5-1.5v-9.5a1.5 1.5 0 0 1 1.5-1.5zM5.25 10.75V7.5M8 10.75V5.25M10.75 10.75V8.75" />`
	entryIcon     = `<path d="M9.5 1.75H4.5a1 1 0 0 0-1 1v10.5a1 1 0 0 0 1 1h7a1 1 0 0 0 1-1V4.75z" /><path d="M9.5 1.75V4.75h3" />`
	taxonomyIcon  = `<path d="M8.2 1.75H2.5a.75.75 0 0 0-.75.75v5.7c0 .2.08.39.22.53l5.55 5.55a.75.75 0 0 0 1.06 0l5.2-5.2a.75.75 0 0 0 0-1.06L8.73 1.97a.75.75 0 0 0-.53-.22Z" /><circle cx="5.1" cy="5.1" r=".9" />`
	mediaIcon     = `<rect x="1.75" y="2.75" width="12.5" height="10.5" rx="1.5" /><circle cx="5.5" cy="6.25" r="1.25" /><path d="m14.25 10.25-3.5-3.5-6.75 6.5" />`
	globalIcon    = `<path d="M1.75 4.75h12.5M1.75 11.25h12.5" /><circle cx="6" cy="4.75" r="1.75" /><circle cx="10" cy="11.25" r="1.75" />`
	pageIcon      = `<rect x="1.75" y="2.75" width="12.5" height="10.5" rx="1.5" /><path d="M1.75 6.25h12.5" />`
	settingsIcon  = `<path d="M2.25 4.75h5.5M10.75 4.75h3M2.25 11.25h3M8.25 11.25h5.5" /><circle cx="9.25" cy="4.75" r="1.5" /><circle cx="6.75" cy="11.25" r="1.5" />`
	usersIcon     = `<circle cx="6" cy="5.25" r="2.5" /><path d="M1.75 13.75c0-2.5 1.9-4.25 4.25-4.25s4.25 1.75 4.25 4.25M10.75 2.9a2.4 2.4 0 0 1 0 4.7M12.25 9.75c1.2.5 2 1.85 2 4" />`
	rolesIcon     = `<path d="M8 1.75 2.75 3.75v4c0 3.1 2.2 5.35 5.25 6.5 3.05-1.15 5.25-3.4 5.25-6.5v-4z" />`
)

// Group is a heading, none for the groups that have no name, and its links.
type Group struct {
	Name  string
	Items []Item
}

// Command is one entry of the command centre.
type Command struct {
	ID    string `json:"id"`
	Label string `json:"label"`
	Group string `json:"group"`
	Href  string `json:"href"`
}

// Navigation is the sidebar and the commands that mirror it.
type Navigation struct {
	Groups   []Group
	Commands []Command
}

// Command groups.
const (
	goTo   = "Go to"
	create = "Create"
)

// Of builds the navigation of an account under the admin's prefix, for the page
// at path. Every group holds at least one item, and exactly one item is current
// where the path is at or under an item's own.
func Of(types content.Types, account access.Account, admin, path string) Navigation {
	groups := []Group{
		{Items: []Item{{Label: "Dashboard", Href: admin, Icon: dashboardIcon}}},
		{Name: "Content", Items: inOrderOfLabel(items(admin, worked(types, account, isContent)))},
		{Items: []Item{{Label: "Media", Href: admin + "/media", Icon: mediaIcon}}},
		{Name: "Globals", Items: inOrderOfLabel(items(admin, worked(types, account, isPlainGlobal)))},
	}
	groups = append(groups, pages(admin, worked(types, account, isPage))...)
	if account.MayManageSettings() {
		groups = append(groups, Group{Items: []Item{{Label: "Settings", Href: admin + "/settings", Icon: settingsIcon}}})
	}
	if account.MayManageUsers() {
		groups = append(groups, Group{Items: []Item{{Label: "Users", Href: admin + "/users", Icon: usersIcon}, {Label: "Roles", Href: admin + "/roles", Icon: rolesIcon}}})
	}

	groups = withoutEmpty(groups)
	markCurrent(groups, admin, path)

	return Navigation{Groups: groups, Commands: commands(groups, types, account, admin)}
}

func isContent(declared content.Type) bool {
	return !declared.IsGlobal() && declared.Heading == ""
}

func isPlainGlobal(declared content.Type) bool {
	return declared.IsGlobal() && declared.Heading == ""
}

func isPage(declared content.Type) bool {
	return declared.Heading != ""
}

// worked is the types in declaration order the account may work in that the
// group takes.
func worked(types content.Types, account access.Account, inGroup func(content.Type) bool) content.Types {
	var found content.Types
	for _, declared := range types {
		if inGroup(declared) && account.Works(declared) {
			found = append(found, declared)
		}
	}

	return found
}

func items(admin string, types content.Types) []Item {
	listed := make([]Item, len(types))
	for i, declared := range types {
		listed[i] = Item{Label: labelOf(declared), Href: admin + "/" + declared.Handle, Icon: iconOf(declared)}
	}

	return listed
}

// iconOf is the icon of a type's kind: a page, a global, a taxonomy or an entry type.
func iconOf(declared content.Type) string {
	switch {
	case declared.Heading != "":
		return pageIcon
	case declared.IsGlobal():
		return globalIcon
	case declared.IsTaxonomy():
		return taxonomyIcon
	}

	return entryIcon
}

// labelOf is a type's name on screen: an entry type's or a taxonomy's plural in
// words (blog_posts is Blog Posts), a global's label, there being one.
func labelOf(declared content.Type) string {
	if declared.IsGlobal() {
		return declared.Label
	}
	words := strings.Split(declared.Plural, "_")
	for i, word := range words {
		words[i] = strings.ToUpper(word[:1]) + word[1:]
	}

	return strings.Join(words, " ")
}

// inOrderOfLabel sorts a named group, which a site's declaration order must not
// decide. Labels are ASCII, as a handle's name is, so no accent needs taking off.
func inOrderOfLabel(listed []Item) []Item {
	sort.SliceStable(listed, func(i, j int) bool {
		return strings.ToLower(listed[i].Label) < strings.ToLower(listed[j].Label)
	})

	return listed
}

// pages is a group for each heading, in the order the first type under it was
// declared.
func pages(admin string, types content.Types) []Group {
	var headings []string
	under := map[string]content.Types{}
	for _, declared := range types {
		if _, known := under[declared.Heading]; !known {
			headings = append(headings, declared.Heading)
		}
		under[declared.Heading] = append(under[declared.Heading], declared)
	}

	groups := make([]Group, len(headings))
	for i, heading := range headings {
		groups[i] = Group{Name: heading, Items: inOrderOfLabel(items(admin, under[heading]))}
	}

	return groups
}

func withoutEmpty(groups []Group) []Group {
	kept := groups[:0]
	for _, group := range groups {
		if len(group.Items) > 0 {
			kept = append(kept, group)
		}
	}

	return kept
}

// commands is every item of the navigation to go to, then a new entry of each
// type the navigation lists under Content or a heading, in declaration order.
func commands(groups []Group, types content.Types, account access.Account, admin string) []Command {
	var listed []Command
	for _, group := range groups {
		for _, item := range group.Items {
			listed = append(listed, Command{ID: item.Href, Label: item.Label, Group: goTo, Href: item.Href})
		}
	}
	for _, declared := range types {
		if declared.IsGlobal() || !account.Works(declared) {
			continue
		}
		listed = append(listed, Command{
			ID: "new-" + declared.Handle, Label: "New " + strings.ToLower(declared.Label),
			Group: create, Href: admin + "/" + declared.Handle + "/new",
		})
	}

	return listed
}

// markCurrent marks the one item whose path is the page's or a parent of it
// ending at a slash, the longest winning. Dashboard is current only at the
// admin's own address, since it is the parent of every other.
func markCurrent(groups []Group, admin, path string) {
	path = normalised(path)
	bestGroup, bestItem, longest := -1, -1, -1
	for g, group := range groups {
		for i, item := range group.Items {
			own := normalised(item.Href)
			isAt := path == own || own != normalised(admin) && strings.HasPrefix(path, own+"/")
			if isAt && len(own) > longest {
				bestGroup, bestItem, longest = g, i, len(own)
			}
		}
	}
	if bestGroup >= 0 {
		groups[bestGroup].Items[bestItem].Current = true
	}
}

// normalised drops the repeated and the trailing slashes of a path.
func normalised(path string) string {
	for strings.Contains(path, "//") {
		path = strings.ReplaceAll(path, "//", "/")
	}

	return strings.TrimRight(path, "/")
}
