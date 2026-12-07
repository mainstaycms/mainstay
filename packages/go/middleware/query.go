package middleware

import (
	"net/http"
	"strings"

	"go.laravel.com/web"
)

// RejectSemicolonQuery refuses a query string with a ';'. net/url drops such a
// pair silently, so sort=title;drop would read as no sort at all instead of
// as the unknown key it is.
type RejectSemicolonQuery struct{}

func (RejectSemicolonQuery) Handle(r *web.Request, next web.Next) *web.Response {
	if strings.Contains(r.URL.RawQuery, ";") {
		return web.Abortf(http.StatusUnprocessableEntity, "the query string may not contain ';'")
	}

	return next(r)
}
