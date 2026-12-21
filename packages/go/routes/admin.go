package routes

import (
	"net/http"
	"slices"
	"strings"

	"go.laravel.com/config"
	"go.laravel.com/routing"
	"go.laravel.com/web"

	"mainstay/content"
	"mainstay/handlers/admin"
	"mainstay/handlers/admin/invitations"
	"mainstay/handlers/admin/passwords"
	"mainstay/handlers/admin/profile"
	"mainstay/handlers/admin/sessions"
	"mainstay/handlers/admin/settings"
	"mainstay/middleware"
	"mainstay/services"
)

// Admin is the identity of the admin: its guest pages, then everything under it
// that an account signed in sees, which later slices fill.
func Admin(route *routing.Router, _ *config.Config) {
	guests := route.Prefix(services.AdminPrefix).
		Limits(web.Limits{Body: content.MaxBodyBytes, Uploads: content.MaxBodyBytes})

	guests.Get("/login", sessions.Create)
	guests.Post("/login", sessions.Store)
	guests.Post("/logout", sessions.Destroy)

	guests.Get("/forgot-password", passwords.Create)
	guests.Post("/forgot-password", passwords.Store)
	guests.Get("/reset-password/{token}", passwords.Edit)
	guests.Post("/reset-password", passwords.Update)

	accounts := guests.Middleware(middleware.RequireAccount{})
	// Any method reaches the guard, so a guest is sent to sign in from every
	// path, and an account signed in is told what the path does not take.
	accounts.Any("/", allowing(admin.Show, http.MethodGet, http.MethodHead))
	accounts.Post("/users/{id}/invite", invitations.Store)
	accounts.Get("/account", profile.Show)
	accounts.Post("/account", profile.Update)
	accounts.Get("/settings", settings.Show)
	accounts.Post("/settings", settings.Update)
	// Paths that take only a POST, and that a guest may not tell from any other path of the admin.
	for _, path := range []string{"/logout", "/reset-password", "/users/{id}/invite"} {
		accounts.Get(path, admin.NotFound)
	}
	// A method no screen of the path takes is the not-found as well, never a 405 that names the methods one takes.
	for _, path := range screenAndFormPaths {
		accounts.Match([]string{http.MethodPut, http.MethodPatch, http.MethodDelete}, path, admin.NotFound)
	}
	accounts.Fallback(admin.NotFound)
}

// screenAndFormPaths are the paths above that take some of GET and POST only.
var screenAndFormPaths = []string{
	"/login", "/logout", "/forgot-password", "/reset-password", "/reset-password/{token}",
	"/account", "/settings", "/users/{id}/invite",
}

// allowing answers the methods a route takes, and a 405 to any other.
func allowing(handler web.Handler, methods ...string) web.Handler {
	return func(r *web.Request) *web.Response {
		if !slices.Contains(methods, r.Method) {
			return web.Abort(http.StatusMethodNotAllowed).WithHeader("Allow", strings.Join(methods, ", "))
		}

		return handler(r)
	}
}
