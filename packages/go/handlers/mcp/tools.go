package mcp

import (
	"net/http"
	"net/url"

	"mainstay/handlers/drafts"
	"mainstay/handlers/drafts/publications"
	"mainstay/handlers/entries"
	"mainstay/handlers/globals"
	"mainstay/handlers/path"
	"mainstay/handlers/types"
)

// shape says which types a `type` argument may name, and so which handles the
// listing gives the caller.
type shape int

const (
	noShape shape = iota
	entryTypes
	globalTypes
	anyType
)

type argument struct {
	name     string
	kind     kind
	required bool
	handles  shape
}

type tool struct {
	name        string
	description string
	arguments   []argument
	readOnly    bool
	destructive bool
	idempotent  bool
	// route is the request the tool stands for, from arguments already checked.
	route func(arguments) call
}

func required(name string, kind kind, handles ...shape) argument {
	return argument{name: name, kind: kind, required: true, handles: append(handles, noShape)[0]}
}

func optional(name string, kind kind) argument { return argument{name: name, kind: kind} }

var (
	locale = optional("locale", kindString)
	depth  = optional("depth", kindInteger)
)

// tools are the fourteen the endpoint serves, one for each route that reads or
// writes content. None restores, deletes for good, uploads or manages accounts:
// no REST route does.
var tools = []tool{
	{
		name: "list-types", description: "List the content types you may read, as GET /types does.", readOnly: true,
		route: func(arguments) call {
			return call{method: http.MethodGet, path: "/types", handler: types.Index}
		},
	},
	{
		name: "describe-type", description: "Describe a content type and its fields, as GET /types/{type} does.", readOnly: true,
		arguments: []argument{required("type", kindString, anyType)},
		route: func(a arguments) call {
			return call{method: http.MethodGet, path: "/types/{type}", params: typeOf(a), handler: types.Show}
		},
	},
	{
		name: "find-entries", description: "List the entries of a type, filtered, sorted and paged, as GET /entries/{type} does.", readOnly: true,
		arguments: []argument{
			required("type", kindString, entryTypes), optional("where", kindObject), optional("sort", kindArray),
			optional("page", kindInteger), optional("perPage", kindInteger), locale, depth,
		},
		route: func(a arguments) call {
			query := a.query("page", "perPage", "locale", "depth")
			if a.has("where") {
				query.Set("where", string(a.raw("where")))
			}
			if sort, _ := a.list("sort"); a.has("sort") {
				query.Set("sort", sort)
			}

			return call{method: http.MethodGet, path: "/entries/{type}", params: typeOf(a), query: query, handler: entries.Index}
		},
	},
	{
		name: "get-entry", description: "Read one entry by its id, as GET /entries/{type}/{id} does.", readOnly: true,
		arguments: []argument{required("type", kindString, entryTypes), required("id", kindInteger), locale, depth},
		route: func(a arguments) call {
			return call{method: http.MethodGet, path: "/entries/{type}/{id}", params: idOf(a), query: a.query("locale", "depth"), handler: entries.Show}
		},
	},
	{
		name: "get-entry-by-path", description: "Read the entry served at a path, as GET /path does.", readOnly: true,
		arguments: []argument{required("path", kindString), locale, depth},
		route: func(a arguments) call {
			query := a.query("locale", "depth")
			query.Set("uri", a.text("path"))

			return call{method: http.MethodGet, path: "/path", query: query, handler: path.Show}
		},
	},
	{
		name: "get-global", description: "Read a global, as GET /globals/{type} does.", readOnly: true,
		arguments: []argument{required("type", kindString, globalTypes), locale, depth},
		route: func(a arguments) call {
			return call{method: http.MethodGet, path: "/globals/{type}", params: typeOf(a), query: a.query("locale", "depth"), handler: globals.Show}
		},
	},
	{
		name: "get-draft", description: "Read a draft by its id, or the draft of an entry or global, as GET /drafts does.", readOnly: true,
		arguments: []argument{optional("id", kindInteger), optional("type", kindString), optional("entry", kindInteger), locale},
		route: func(a arguments) call {
			if a.has("id") {
				return call{method: http.MethodGet, path: "/drafts/{id}", params: map[string]string{"id": a.integer("id")}, query: a.query("locale"), handler: drafts.Show}
			}
			query := a.query("entry", "locale")
			query.Set("type", a.text("type"))

			return call{method: http.MethodGet, path: "/drafts", query: query, handler: drafts.Index}
		},
	},
	{
		name: "save-draft", description: "Save values into a draft of an entry, a new entry or a global, as POST /drafts does. Needs the capability to edit it.",
		arguments: []argument{required("type", kindString, anyType), required("data", kindObject), optional("entry", kindInteger), optional("draft", kindInteger), locale},
		route: func(a arguments) call {
			body := objectOf(member{"type", a.raw("type")}, member{"data", a.raw("data")}, member{"entry", a.number("entry")}, member{"draft", a.number("draft")}, member{"locale", a.raw("locale")})

			return call{method: http.MethodPost, path: "/drafts", body: body, handler: drafts.Store}
		},
	},
	{
		name: "publish-draft", description: "Put a draft live, as POST /drafts/{id}/publish does. Needs the capability to publish it.",
		arguments: []argument{required("id", kindInteger)},
		route: func(a arguments) call {
			return call{method: http.MethodPost, path: "/drafts/{id}/publish", params: map[string]string{"id": a.integer("id")}, handler: publications.Store}
		},
	},
	{
		name: "discard-draft", description: "Discard a draft, as DELETE /drafts/{id} does.", destructive: true,
		arguments: []argument{required("id", kindInteger)},
		route: func(a arguments) call {
			return call{method: http.MethodDelete, path: "/drafts/{id}", params: map[string]string{"id": a.integer("id")}, handler: drafts.Destroy}
		},
	},
	{
		name: "create-entry", description: "Create an entry, as POST /entries/{type} does. Needs the capability to create it.",
		arguments: []argument{required("type", kindString, entryTypes), required("data", kindObject), locale},
		route: func(a arguments) call {
			return call{method: http.MethodPost, path: "/entries/{type}", params: typeOf(a), body: dataOf(a), handler: entries.Store}
		},
	},
	{
		name: "update-entry", description: "Update an entry, as PATCH /entries/{type}/{id} does. Needs the capability to update it.", idempotent: true,
		arguments: []argument{required("type", kindString, entryTypes), required("id", kindInteger), required("data", kindObject), locale},
		route: func(a arguments) call {
			return call{method: http.MethodPatch, path: "/entries/{type}/{id}", params: idOf(a), body: dataOf(a), handler: entries.Update}
		},
	},
	{
		name: "trash-entry", description: "Trash an entry, as DELETE /entries/{type}/{id} does. Needs the capability to delete it.", destructive: true,
		arguments: []argument{required("type", kindString, entryTypes), required("id", kindInteger)},
		route: func(a arguments) call {
			return call{method: http.MethodDelete, path: "/entries/{type}/{id}", params: idOf(a), handler: entries.Destroy}
		},
	},
	{
		name: "save-global", description: "Write a global, as PUT /globals/{type} does. Needs the capability to edit it.", idempotent: true,
		arguments: []argument{required("type", kindString, globalTypes), required("data", kindObject), locale},
		route: func(a arguments) call {
			return call{method: http.MethodPut, path: "/globals/{type}", params: typeOf(a), body: dataOf(a), handler: globals.Update}
		},
	},
}

func typeOf(a arguments) map[string]string { return map[string]string{"type": a.text("type")} }

func idOf(a arguments) map[string]string {
	return map[string]string{"type": a.text("type"), "id": a.integer("id")}
}

// dataOf is a write's body: its data, as sent, and its locale.
func dataOf(a arguments) []byte {
	return objectOf(member{"data", a.raw("data")}, member{"locale", a.raw("locale")})
}

// query is the query string of the integer and string arguments named, as the
// route is sent them.
func (a arguments) query(names ...string) url.Values {
	query := url.Values{}
	for _, name := range names {
		switch {
		case !a.has(name):
		case a.raw(name).Kind() == '"':
			query.Set(name, a.text(name))
		default:
			query.Set(name, a.integer(name))
		}
	}

	return query
}

func toolNamed(name string) (tool, bool) {
	for _, candidate := range tools {
		if candidate.name == name {
			return candidate, true
		}
	}

	return tool{}, false
}
