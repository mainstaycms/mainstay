package middleware

import (
	"crypto/subtle"
	"errors"
	"net/http"

	"go.laravel.com/auth"
	"go.laravel.com/web"

	"mainstay/handlers/admin"
)

// tokenHeader carries the form token where a page's script sends it.
const tokenHeader = "X-CSRF-TOKEN"

// VerifyFormToken refuses a request that is not a page's own: any method but
// GET, HEAD and OPTIONS needs the session's form token, as the _token field or
// the X-CSRF-TOKEN header, unless the browser says Sec-Fetch-Site: same-origin,
// which no page's script can say. It sets no cookie of its own, which the
// framework's ValidateCSRFToken does for scripts that read one.
type VerifyFormToken struct{}

func (VerifyFormToken) Handle(r *web.Request, next web.Next) *web.Response {
	switch r.Method {
	case http.MethodGet, http.MethodHead, http.MethodOptions:
		return next(r)
	}
	if r.Header.Get("Sec-Fetch-Site") == "same-origin" {
		return next(r)
	}

	sent, err := formToken(r)
	if err != nil {
		return web.Fail(err)
	}
	if sent == "" || subtle.ConstantTimeCompare([]byte(sent), []byte(r.Session().Token())) != 1 {
		return web.Fail(&web.Error{Status: 419, Message: "CSRF token mismatch."})
	}

	return next(r)
}

func formToken(r *web.Request) (string, error) {
	// A body that cannot be read carries no token, which is a 419 like any other; one that is too large is a 413.
	if err := r.ParseInput(); err != nil {
		var refused *web.Error
		if errors.As(err, &refused) && refused.Status == http.StatusRequestEntityTooLarge {
			return "", err
		}

		return r.Header.Get(tokenHeader), nil
	}
	var body struct {
		Token string `json:"_token"`
	}
	if err := r.BindInto(&body); err == nil && body.Token != "" {
		return body.Token, nil
	}

	return r.Header.Get(tokenHeader), nil
}

// RequireAccount sends a guest to the sign-in page, remembering the address
// asked for with GET to go back to.
type RequireAccount struct{}

func (RequireAccount) Handle(r *web.Request, next web.Next) *web.Response {
	if auth.Check(r) {
		return next(r)
	}
	if r.Method == http.MethodGet {
		admin.RememberIntended(r)
	}

	return web.Redirect(admin.LoginPath)
}
