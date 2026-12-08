package middleware

import (
	"strings"

	"go.laravel.com/web"

	"mainstay/access"
	"mainstay/actions"
)

// Authenticate tells who the caller is from the Authorization header and
// nothing else. A Bearer secret that is not stored is refused, never read as
// nobody. web.Request.BearerToken is not used: it trims the secret, and one
// that is not exactly the stored one must not pass.
type Authenticate struct{}

func (Authenticate) Handle(r *web.Request, next web.Next) *web.Response {
	scheme, secret, _ := strings.Cut(r.Header.Get("Authorization"), " ")
	if !strings.EqualFold(scheme, "Bearer") {
		return next(r)
	}

	caller, found, err := actions.FindCaller(r, secret)
	if err != nil {
		return web.Fail(err)
	}
	if !found {
		return web.Fail(access.Unauthenticated())
	}

	return next(r.WithContext(access.WithCaller(r, caller)))
}
