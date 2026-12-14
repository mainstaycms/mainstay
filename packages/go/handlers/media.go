package handlers

import (
	"net/url"
	"strings"
	"time"

	"go.laravel.com/urls"
	"go.laravel.com/web"

	"mainstay/content"
	"mainstay/services"
)

// How long a signed address works after the read that gave it.
const signedLifetime = time.Hour

// MediaAddress is where a file of an item is reached, on the scheme and host the
// request came to: the public route for a public item, and otherwise the signed
// route, signed with APP_KEY over the path and the expiry.
func MediaAddress(r *web.Request, item content.MediaItem, file string) (string, error) {
	if item.IsPublic() {
		return r.Root() + services.MediaPath + "/" + file, nil
	}
	path := services.SignedMediaPath + "/" + file
	signed, err := urls.TemporarySignedURL(r, path, signedLifetime, nil)
	if err != nil {
		return "", err
	}
	// The framework signs under APP_URL; only the query is taken from there.
	parsed, err := url.Parse(signed)
	if err != nil {
		return "", err
	}

	return r.Root() + path + "?" + parsed.RawQuery, nil
}

// IsSigned says the request's address is one this app signed and has not
// expired. The framework compares in constant time; an address that never
// expires is none of this app's.
func IsSigned(r *web.Request) bool {
	// The framework reads the hex in either case; only the lowercase it issues is
	// the address that was signed.
	signature := r.URL.Query().Get("signature")

	return r.URL.Query().Has("expires") && signature == strings.ToLower(signature) && r.HasValidSignature()
}
