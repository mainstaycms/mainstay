package routes

import (
	"go.laravel.com/config"
	"go.laravel.com/routing"

	"mainstay/handlers/about"
	"mainstay/handlers/entries"
	"mainstay/handlers/types"
	"mainstay/middleware"
)

func API(route *routing.Router, cfg *config.Config) {
	route = route.Middleware(middleware.RejectUnreadableQuery{})

	route.Get("/", about.Show)

	route.Get("/types", types.Index)
	route.Get("/types/{type}", types.Show)

	route.Get("/entries/{type}", entries.Index)
	route.Get("/entries/{type}/{id}", entries.Show).Where("id", routing.Number)
}
