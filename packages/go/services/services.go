package services

import (
	"context"

	laravel "go.laravel.com"
	"go.laravel.com/config"

	"mainstay/content"
	"mainstay/site"
)

type Services struct {
	// Types are the content types the app serves and stores.
	Types content.Types
}

func New(env *config.Env, app *laravel.App) Services {
	return Services{Types: site.Types}
}

func From(ctx context.Context) *Services {
	return laravel.ServicesOf[*Services](ctx)
}
