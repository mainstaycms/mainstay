// Package path finds the entry at a path.
package path

import (
	"errors"
	"net/http"

	"go.laravel.com/web"

	"mainstay/access"
	"mainstay/actions"
	"mainstay/handlers"
	"mainstay/paths"
	"mainstay/services"
)

// Show is the entry at a path in a locale, as its read by id answers. Every
// entry the caller may not read is the same 404 as nothing there, never a 401 or
// a 403: the caller named a path and no type, and a refusal would say it is taken.
func Show(r *web.Request) *web.Response {
	query := handlers.Query(r)
	locale, err := handlers.QueryLocale(r, query)
	if err != nil {
		return web.Fail(err)
	}
	depth, err := handlers.QueryDepth(r, query)
	if err != nil {
		return web.Fail(err)
	}

	uri := query.Get("uri")
	handle, id, found, err := paths.Lookup(r, locale, uri)
	if err != nil {
		return web.Fail(err)
	}
	declared, known := services.From(r).Types.Find(handle)
	if !found || !known || declared.Route.IsZero() {
		return nothing()
	}
	seen, mayRead := access.CallerOf(r).View(declared)
	if !mayRead {
		return nothing()
	}
	entry, err := actions.FindEntry(r, seen, locale, id)
	// Trashed since the lookup, and its 404 would name the type.
	if refusal, ok := errors.AsType[*web.Error](err); ok && refusal.Status == http.StatusNotFound {
		return nothing()
	}
	if err != nil {
		return web.Fail(err)
	}
	// Moved since the lookup: the path it answered from is no longer its own.
	if entry.URI == nil || *entry.URI != uri {
		return nothing()
	}

	return handlers.Payload(r, seen, locale, depth, entry)
}

func nothing() *web.Response {
	return web.Fail(web.Errorf(http.StatusNotFound, "There is nothing at that path."))
}
