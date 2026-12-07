// Package handlers holds what the resource handlers share.
package handlers

import (
	"net/http"

	"go.laravel.com/web"

	"mainstay/content"
	"mainstay/services"
)

// RouteType is the content type the path names, and a 404 for a handle no type has.
func RouteType(r *web.Request) (content.Type, error) {
	handle := r.PathValue("type")
	declared, found := services.From(r).Types.Find(handle)
	if !found {
		return content.Type{}, web.Errorf(http.StatusNotFound, "There is no type %q.", handle)
	}

	return declared, nil
}
