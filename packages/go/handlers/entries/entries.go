package entries

import (
	"net/http"

	"go.laravel.com/web"

	"mainstay/actions"
	"mainstay/content"
	"mainstay/handlers"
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
