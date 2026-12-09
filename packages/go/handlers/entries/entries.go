package entries

import (
	"errors"
	"net/http"
	"slices"

	"go.laravel.com/web"

	"mainstay/access"
	"mainstay/actions"
	"mainstay/content"
	"mainstay/handlers"
	"mainstay/services"
)

func Index(r *web.Request) *web.Response {
	declared, err := handlers.RouteType(r)
	if err != nil {
		return web.Fail(err)
	}

	query, err := handlers.Query(r)
	if err != nil {
		return web.Fail(err)
	}

	where, err := handlers.QueryWhere(query)
	if err != nil {
		return web.Fail(err)
	}

	listing, err := declared.ParseListing(query.Get("page"), query.Get("perPage"), query.Get("sort"), where)
	if err != nil {
		return web.Abortf(http.StatusUnprocessableEntity, "%s", err)
	}

	locale, err := handlers.QueryLocale(r, query)
	if err != nil {
		return web.Fail(err)
	}

	entries, total, err := actions.EntriesPage(r, declared, locale, listing)
	if err != nil {
		return web.Fail(err)
	}

	payloads := make([]content.Payload, len(entries))
	for index, entry := range entries {
		payloads[index] = declared.PayloadOf(locale, entry)
	}

	return web.JSON(map[string]any{"data": payloads, "meta": listing.Meta(total)})
}

func Show(r *web.Request) *web.Response {
	declared, err := handlers.RouteType(r)
	if err != nil {
		return web.Fail(err)
	}

	id, err := r.PathInt("id")
	if err != nil {
		return web.Fail(err)
	}

	query, err := handlers.Query(r)
	if err != nil {
		return web.Fail(err)
	}

	locale, err := handlers.QueryLocale(r, query)
	if err != nil {
		return web.Fail(err)
	}

	entry, err := actions.FindEntry(r, declared, locale, id)
	if err != nil {
		return web.Fail(err)
	}

	return web.JSON(declared.PayloadOf(locale, entry))
}

// Store decides who may create before it looks at the body, so a refusal says
// nothing about what was sent.
func Store(r *web.Request) *web.Response {
	declared, err := handlers.RouteType(r)
	if err != nil {
		return web.Fail(err)
	}
	if err := access.CallerOf(r).AuthorizeCreate(declared); err != nil {
		return web.Fail(err)
	}

	body, err := handlers.JSONBody(r)
	if err != nil {
		return web.Fail(err)
	}

	create, err := declared.ParseCreate(body, services.From(r).Locales)
	if invalid, ok := errors.AsType[content.FieldErrors](err); ok {
		return web.JSON(map[string]any{"message": invalid.Error(), "errors": invalid}).
			WithStatus(http.StatusUnprocessableEntity)
	}
	if err != nil {
		return web.Abortf(http.StatusUnprocessableEntity, "%s", err)
	}

	ownerID, _ := access.CallerOf(r).AccountID()
	entry, err := actions.CreateEntry(r, declared, create, ownerID)
	if err != nil {
		return web.Fail(err)
	}

	return web.JSON(declared.PayloadOf(create.Locale, entry)).WithStatus(http.StatusCreated)
}

// Update decides who may update before it looks at the body, as Store does, with
// one exception the contract's order makes: an entry not written in the default
// locale is a 404 to an update that names no locale, whoever sends it, so the
// body is peeked at, and kept, only for such an entry. A body that cannot be
// read names no locale.
func Update(r *web.Request) *web.Response {
	declared, id, record, err := findWritable(r)
	if err != nil {
		return web.Fail(err)
	}

	var body []byte
	bodyRead := false
	locales := services.From(r).Locales
	if !slices.Contains(record.WrittenIn, locales[0]) {
		var bodyErr error
		body, bodyErr = handlers.JSONBody(r)
		if bodyErr != nil || !content.NamesLocale(body) {
			return web.Fail(actions.EntryNotWrittenIn(declared, id, locales[0]))
		}
		bodyRead = true
	}

	if err := access.CallerOf(r).AuthorizeUpdate(declared, record.Owner); err != nil {
		return web.Fail(err)
	}

	if !bodyRead {
		var bodyErr error
		if body, bodyErr = handlers.JSONBody(r); bodyErr != nil {
			return web.Fail(bodyErr)
		}
	}

	update, err := declared.ParseUpdate(body, locales, record.WrittenIn)
	if invalid, ok := errors.AsType[content.FieldErrors](err); ok {
		return web.JSON(map[string]any{"message": invalid.Error(), "errors": invalid}).
			WithStatus(http.StatusUnprocessableEntity)
	}
	if err != nil {
		return web.Abortf(http.StatusUnprocessableEntity, "%s", err)
	}

	entry, err := actions.UpdateEntry(r, declared, id, update)
	if err != nil {
		return web.Fail(err)
	}

	return web.JSON(declared.PayloadOf(update.Locale, entry))
}

// Destroy trashes an entry in every locale. The caller is judged by the entry's
// owner, and the request's body and query are never looked at.
func Destroy(r *web.Request) *web.Response {
	declared, id, record, err := findWritable(r)
	if err != nil {
		return web.Fail(err)
	}
	if err := access.CallerOf(r).AuthorizeDelete(declared, record.Owner); err != nil {
		return web.Fail(err)
	}
	if err := actions.TrashEntry(r, declared, id); err != nil {
		return web.Fail(err)
	}

	return web.NoContent()
}

// findWritable is the type and the entry a write names, in the contract's order:
// a 404 for a handle no type has, a 401 for nobody on a private type, and a 404
// for an id that is no entry of the type, past 64 bits or trashed included.
func findWritable(r *web.Request) (content.Type, int64, actions.EntryRecord, error) {
	declared, err := handlers.RouteType(r)
	if err != nil {
		return content.Type{}, 0, actions.EntryRecord{}, err
	}
	id, err := r.PathInt("id")
	if err != nil {
		return content.Type{}, 0, actions.EntryRecord{}, err
	}
	record, err := actions.FindEntryRecord(r, declared, id)

	return declared, id, record, err
}
