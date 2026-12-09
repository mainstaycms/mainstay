package globals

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

func Show(r *web.Request) *web.Response {
	declared, err := handlers.RouteGlobal(r)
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

	record, err := actions.FindGlobal(r, declared, locale)
	if err != nil {
		return web.Fail(err)
	}

	return web.JSON(declared.PayloadOf(locale, record))
}

// Update decides who may write before it looks at the body, as entries.Store
// does, and the body's size before what it holds. The contract's order makes
// one more look at the body ahead of its values: a global not written in the
// default locale is a 404 to a write that names no locale, so the body is peeked
// at for its locale alone, and one that cannot be read names none.
func Update(r *web.Request) *web.Response {
	declared, err := handlers.RouteGlobalToWrite(r)
	if err != nil {
		return web.Fail(err)
	}
	if err := access.CallerOf(r).AuthorizeGlobalWrite(declared); err != nil {
		return web.Fail(err)
	}

	body, err := handlers.ReadBody(r)
	if err != nil {
		return web.Fail(err)
	}
	writtenIn, err := actions.GlobalLocales(r, declared)
	if err != nil {
		return web.Fail(err)
	}

	notJSON := handlers.RequireJSON(r)
	locales := services.From(r).Locales
	if !slices.Contains(writtenIn, locales[0]) && (notJSON != nil || !content.NamesLocale(body)) {
		return web.Fail(actions.GlobalNotWrittenIn(declared, locales[0]))
	}
	if notJSON != nil {
		return web.Fail(notJSON)
	}

	update, err := declared.ParseGlobalWrite(body, locales, writtenIn)
	if invalid, ok := errors.AsType[content.FieldErrors](err); ok {
		return web.JSON(map[string]any{"message": invalid.Error(), "errors": invalid}).
			WithStatus(http.StatusUnprocessableEntity)
	}
	if err != nil {
		return web.Abortf(http.StatusUnprocessableEntity, "%s", err)
	}

	record, err := actions.WriteGlobal(r, declared, update)
	if err != nil {
		return web.Fail(err)
	}

	return web.JSON(declared.PayloadOf(update.Locale, record))
}
