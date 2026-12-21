package services

import (
	"context"

	laravel "go.laravel.com"
	"go.laravel.com/config"

	"mainstay/assets"
	"mainstay/content"
	"mainstay/identity"
	"mainstay/paths"
	"mainstay/site"
)

type Services struct {
	// Types are the content types the app serves and stores.
	Types content.Types
	// Locales are the content locales, the default one first.
	Locales content.Locales
	// Addresses is where paths are served, and what else answers there.
	Addresses paths.Addresses
	// Schemas keeps what GET /schema answers each class of caller.
	Schemas *content.Schemas
	// Hasher hashes and checks account passwords, a few at a time.
	Hasher *identity.Hasher
	// Throttle counts failed sign-ins, and the current passwords an account
	// page is given wrong.
	Throttle *identity.Throttle
	// Dist is the admin's build, which is served unchanged.
	Dist *assets.Dist
}

// The paths the app's own routes are served on; the framework serves its disks
// under /storage.
const (
	APIPrefix   = "/api/mainstay"
	AdminPrefix = "/admin"
	HealthPath  = "/up"
	// AssetsPath is where the files of the admin's build are served, all under
	// the one address the stylesheet names its fonts relative to.
	AssetsPath  = "/vendor/mainstay"
	storagePath = "/storage"
	// The media routes: a public file's, and beneath it the signed one.
	MediaPath       = "/media"
	SignedMediaPath = MediaPath + "/s"
)

// defaultDist is the build as the repository lays it out, from the folder the
// app runs in.
const defaultDist = "../cms/dist"

func New(env *config.Env, app *laravel.App) Services {
	addresses := paths.Addresses{Prefixes: site.Prefixes, Under: []string{APIPrefix, AdminPrefix, storagePath, MediaPath, AssetsPath}, At: []string{HealthPath}}
	if err := paths.Check(site.Types, site.Locales, addresses); err != nil {
		panic(err)
	}

	return Services{Types: site.Types, Locales: site.Locales, Addresses: addresses, Schemas: &content.Schemas{}, Hasher: identity.NewHasher(), Throttle: identity.NewThrottle(), Dist: &assets.Dist{Folder: env.String("MAINSTAY_DIST", defaultDist)}}
}

func From(ctx context.Context) *Services {
	return laravel.ServicesOf[*Services](ctx)
}
