package entries

import (
	"net/http"

	"go.laravel.com/web"

	"mainstay/actions"
	"mainstay/content"
)

func Index(r *web.Request) *web.Response {
	declared, err := actions.FindType(r, r.PathValue("type"))
	if err != nil {
		return web.Fail(err)
	}

	query := r.URL.Query()
	listing, err := declared.ParseListing(query.Get("page"), query.Get("perPage"), query.Get("sort"))
	if err != nil {
		return web.Abortf(http.StatusUnprocessableEntity, "%s", err)
	}

	entries, total, err := actions.EntriesPage(r, declared, listing)
	if err != nil {
		return web.Fail(err)
	}

	payloads := make([]content.Payload, len(entries))
	for index, entry := range entries {
		payloads[index] = entry.Payload(declared)
	}

	return web.JSON(map[string]any{"data": payloads, "meta": listing.Meta(total)})
}

func Show(r *web.Request) *web.Response {
	declared, err := actions.FindType(r, r.PathValue("type"))
	if err != nil {
		return web.Fail(err)
	}

	number, err := r.PathInt("id")
	if err != nil {
		return web.Fail(err)
	}

	entry, err := actions.FindEntry(r, declared, number)
	if err != nil {
		return web.Fail(err)
	}

	return web.JSON(entry.Payload(declared))
}
