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

// QueryLocale is the content locale the query asks for, and a 422 for one the
// site does not have.
func QueryLocale(r *web.Request) (string, error) {
	locale, err := services.From(r).Locales.Resolve(r.URL.Query().Get("locale"))
	if err != nil {
		return "", web.Errorf(http.StatusUnprocessableEntity, "%s", err)
	}

	return locale, nil
}
