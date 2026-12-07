package tests

import (
	"context"
	"testing"
	"time"

	"go.laravel.com/date"
	"go.laravel.com/db"
	"go.laravel.com/laraveltest"

	"mainstay/actions"
	"mainstay/bootstrap"
	"mainstay/content"
	"mainstay/services"
)

// Types are the tests' own, so they hold whatever the site declares.
var Types = content.NewTypes(
	content.MustDeclare[Article](),
	content.MustDeclare[BlogPost](),
	content.MustDeclare[Note](),
)

type Article struct {
	Views  int64      `json:"views"`
	Rating *float64   `json:"rating"`
	Status string     `json:"status" options:"draft,live"`
	Done   *bool      `json:"done"`
	Day    *date.Date `json:"day"`
	At     *time.Time `json:"at"`
	Body   *string    `json:"body" cms:"textarea"`
}

type BlogPost struct{}

type Note struct{}

func New(t testing.TB, with ...laraveltest.Option) *laraveltest.Client {
	with = append([]laraveltest.Option{
		laraveltest.Env(map[string]string{
			"APP_ENV":           "testing",
			"APP_DEBUG":         "true",
			"OTEL_SDK_DISABLED": "true",
		}),
		laraveltest.RefreshDatabase,
	}, with...)

	// The app has no migrations. The test database gets its tables from one, so
	// they exist before the transaction each test rolls back.
	options := bootstrap.Options()
	options.Migrations = []db.Migration{{Name: "2026_12_07_000000_sync_test_types", Run: func(ctx context.Context) error {
		_, err := actions.Sync(ctx, Types)

		return err
	}}}

	client := laraveltest.New(t, options, with...)
	services.From(client.Context()).Types = Types

	return client
}
