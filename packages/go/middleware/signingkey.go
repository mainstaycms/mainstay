package middleware

import (
	"errors"

	"go.laravel.com/config"
	"go.laravel.com/crypt"
	"go.laravel.com/web"
)

// Signed media addresses are only as good as the key that signs them.
const signingKeyBytes = 32

var errNoSigningKey = errors.New("APP_KEY and APP_PREVIOUS_KEYS must each be 32 random bytes: run `go run . key:generate`")

// RequireSigningKey refuses every request of an app without a usable APP_KEY,
// before anything is read or written: a write would otherwise be stored and then
// fail to sign what it answers. Commands run, so key:generate can make one.
func RequireSigningKey(app config.App) web.MiddlewareFunc {
	// The encrypter holds the key and every previous one, which still verifies,
	// to the cipher's length.
	_, err := crypt.New(app.Key, app.Cipher, app.PreviousKeys...)
	usable := err == nil && app.Cipher.KeySize() >= signingKeyBytes

	return func(r *web.Request, next web.Next) *web.Response {
		if !usable {
			return web.Fail(errNoSigningKey)
		}

		return next(r)
	}
}
