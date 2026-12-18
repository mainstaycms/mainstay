package routes

import (
	"net/http"

	"go.laravel.com/config"
	"go.laravel.com/routing"
	"go.laravel.com/web"

	"mainstay/content"

	"mainstay/handlers/about"
	"mainstay/handlers/drafts"
	"mainstay/handlers/drafts/publications"
	"mainstay/handlers/entries"
	"mainstay/handlers/globals"
	"mainstay/handlers/mcp"
	"mainstay/handlers/path"
	"mainstay/handlers/schema"
	"mainstay/handlers/types"
	"mainstay/middleware"
)

func API(route *routing.Router, cfg *config.Config) {
	unrouted := route
	route = route.Middleware(middleware.Authenticate{})

	route.Get("/", about.Show)

	route.Get("/types", types.Index)
	route.Get("/types/{type}", types.Show)

	route.Get("/schema", schema.Show)

	route.Post("/mcp", mcp.NewEndpoint().Serve).
		Middleware(middleware.LeaveBodyUnread{}).
		Limits(web.Limits{Body: content.MaxBodyBytes, Uploads: content.MaxBodyBytes})

	route.Get("/entries/{type}", entries.Index)
	route.Get("/entries/{type}/{id}", entries.Show).Where("id", routing.Number)

	route.Post("/entries/{type}", entries.Store).
		Middleware(middleware.LeaveBodyUnread{}).
		Limits(web.Limits{Body: content.MaxBodyBytes, Uploads: content.MaxBodyBytes})

	route.Patch("/entries/{type}/{id}", entries.Update).Where("id", routing.Number).
		Middleware(middleware.LeaveBodyUnread{}).
		Limits(web.Limits{Body: content.MaxBodyBytes, Uploads: content.MaxBodyBytes})

	route.Get("/globals/{type}", globals.Show)

	route.Put("/globals/{type}", globals.Update).
		Middleware(middleware.LeaveBodyUnread{}).
		Limits(web.Limits{Body: content.MaxBodyBytes, Uploads: content.MaxBodyBytes})

	// No body is read, so a malformed one cannot be answered ahead of the 404 and
	// the 403.
	route.Delete("/entries/{type}/{id}", entries.Destroy).Where("id", routing.Number).
		Middleware(middleware.LeaveBodyUnread{})

	route.Get("/path", path.Show)

	route.Get("/drafts", drafts.Index)
	route.Get("/drafts/{id}", drafts.Show).Where("id", routing.Number)

	route.Post("/drafts", drafts.Store).
		Middleware(middleware.LeaveBodyUnread{}).
		Limits(web.Limits{Body: content.MaxBodyBytes, Uploads: content.MaxBodyBytes})

	route.Post("/drafts/{id}/publish", publications.Store).Where("id", routing.Number).
		Middleware(middleware.LeaveBodyUnread{})

	route.Delete("/drafts/{id}", drafts.Destroy).Where("id", routing.Number).
		Middleware(middleware.LeaveBodyUnread{})

	// A path no route has is a 404 whatever the body: the router would parse a
	// malformed one first and answer 400.
	unrouted.Fallback(func(*web.Request) *web.Response {
		return web.Abort(http.StatusNotFound)
	}).Middleware(middleware.LeaveBodyUnread{})
}
