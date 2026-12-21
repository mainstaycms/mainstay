// Package assets answers the requests for the admin's build.
package assets

import (
	"net/http"
	"strings"

	"go.laravel.com/web"

	"mainstay/services"
)

// Show answers a file of the build with its own bytes, to anyone. Every answer
// is revalidated against the file's digest, so a browser never keeps a build
// that has changed. The route is outside the session, so none sets a cookie.
func Show(r *web.Request) *web.Response {
	served, found, err := services.From(r).Dist.Lookup(r.PathValue("file"))
	if err != nil {
		return web.Fail(err)
	}
	if !found {
		return web.Text("Not found").WithStatus(http.StatusNotFound).WithHeader("Cache-Control", "no-store")
	}

	response := web.Text("").
		WithHeader("Content-Type", served.ContentType).
		WithHeader("Cache-Control", "no-cache").
		WithHeader("ETag", served.ETag).
		WithHeader("X-Content-Type-Options", "nosniff")
	if strings.Contains(r.Header.Get("If-None-Match"), served.ETag) {
		return response.WithStatus(http.StatusNotModified)
	}
	response.Body = served.Bytes

	return response
}
