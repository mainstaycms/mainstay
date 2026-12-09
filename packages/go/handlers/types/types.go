package types

import (
	"go.laravel.com/web"

	"mainstay/access"
	"mainstay/content"
	"mainstay/handlers"
	"mainstay/services"
)

func Index(r *web.Request) *web.Response {
	caller := access.CallerOf(r)

	descriptions := []content.Description{}
	for _, declared := range services.From(r).Types {
		if view, mayRead := caller.View(declared); mayRead {
			descriptions = append(descriptions, view.Describe())
		}
	}

	return web.JSON(map[string]any{"data": descriptions})
}

func Show(r *web.Request) *web.Response {
	declared, err := handlers.RouteAnyType(r)
	if err != nil {
		return web.Fail(err)
	}

	return web.JSON(declared.Describe())
}
