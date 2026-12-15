package types

import (
	"go.laravel.com/web"

	"mainstay/access"
	"mainstay/content"
	"mainstay/handlers"
	"mainstay/services"
)

func Index(r *web.Request) *web.Response {
	readable := access.CallerOf(r).Views(services.From(r).Types)

	descriptions := []content.Description{}
	for _, view := range readable {
		descriptions = append(descriptions, view.Describe(readable))
	}

	return web.JSON(map[string]any{"data": descriptions})
}

func Show(r *web.Request) *web.Response {
	declared, err := handlers.RouteAnyType(r)
	if err != nil {
		return web.Fail(err)
	}

	return web.JSON(declared.Describe(access.CallerOf(r).Views(services.From(r).Types)))
}
