package middleware

import (
	"net/http"
	"net/url"

	"go.laravel.com/web"
)

// RejectUnreadableQuery refuses a query string net/url cannot read whole: it
// drops a pair holding a ';' or a bad escape silently, so sort=title;drop or
// locale=%zz would read as not given instead of as the unknown value it is.
type RejectUnreadableQuery struct{}

func (RejectUnreadableQuery) Handle(r *web.Request, next web.Next) *web.Response {
	if _, err := url.ParseQuery(r.URL.RawQuery); err != nil {
		return web.Abortf(http.StatusUnprocessableEntity, "the query string may not contain ';' or a malformed escape")
	}

	return next(r)
}
