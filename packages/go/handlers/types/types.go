package types

import (
	"go.laravel.com/web"

	"mainstay/content"
	"mainstay/handlers"
	"mainstay/services"
)

func Index(r *web.Request) *web.Response {
	declared := services.From(r).Types

	descriptions := make([]content.Description, len(declared))
	for index, declaredType := range declared {
		descriptions[index] = declaredType.Describe()
	}

	return web.JSON(map[string]any{"data": descriptions})
}

func Show(r *web.Request) *web.Response {
	declared, err := handlers.RouteType(r)
	if err != nil {
		return web.Fail(err)
	}

	return web.JSON(declared.Describe())
}
