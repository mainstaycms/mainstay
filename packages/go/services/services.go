package services

import (
	"context"

	laravel "go.laravel.com"
	"go.laravel.com/config"

	"mainstay/content"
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
}

// The paths the app's own routes are served on; the framework serves its disks
// under /storage.
const (
	APIPrefix   = "/api/mainstay"
	HealthPath  = "/up"
	storagePath = "/storage"
	// The media routes: a public file's, and beneath it the signed one.
	MediaPath       = "/media"
	SignedMediaPath = MediaPath + "/s"
)

func New(env *config.Env, app *laravel.App) Services {
	addresses := paths.Addresses{Prefixes: site.Prefixes, Under: []string{APIPrefix, storagePath, MediaPath}, At: []string{HealthPath}}
	if err := paths.Check(site.Types, site.Locales, addresses); err != nil {
		panic(err)
	}

	return Services{Types: site.Types, Locales: site.Locales, Addresses: addresses, Schemas: &content.Schemas{}}
}

func From(ctx context.Context) *Services {
	return laravel.ServicesOf[*Services](ctx)
}
