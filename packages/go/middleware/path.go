package middleware

import (
	"net/http"
	"strings"
	"unicode/utf8"

	"go.laravel.com/web"
)

// RejectMalformedPath refuses a path that is not valid UTF-8, as the contract
// has every app do before routing. It runs as global middleware, where no route
// yet says that the API answers in JSON, so APIPrefix does.
type RejectMalformedPath struct {
	APIPrefix string
}

func (m RejectMalformedPath) Handle(r *web.Request, next web.Next) *web.Response {
	if utf8.ValidString(r.URL.Path) {
		return next(r)
	}

	const message = "Malformed URL."
	if strings.HasPrefix(r.URL.Path, m.APIPrefix+"/") {
		return web.JSON(map[string]string{"message": message}).WithStatus(http.StatusBadRequest)
	}

	return web.Abortf(http.StatusBadRequest, message)
}
