package tests

import (
	"context"
	"testing"
	"time"

	"go.laravel.com/crypt"
	"go.laravel.com/date"
	"go.laravel.com/db"
	"go.laravel.com/laraveltest"

	"mainstay/actions"
	"mainstay/bootstrap"
	"mainstay/content"
	"mainstay/services"
)

// Locales and Types are the tests' own, so they hold whatever the site declares.
var Locales = content.NewLocales("en", "nl")

var Blocks = content.NewBlocks(
	content.MustDeclareBlock[Panel](content.BlockOptions{Blocks: []string{"panel"}, Text: true}),
)

var Types = content.NewTypes(
	content.MustDeclare[Article](content.Options{Plural: "articles", Public: true}),
	content.MustDeclare[BlogPost](content.Options{Plural: "blog_posts", Public: true}),
	content.MustDeclare[Note](content.Options{Plural: "notes", Public: true}),
	content.MustDeclare[Memo](content.Options{Plural: "memos"}),
	content.MustDeclare[Sample](content.Options{Plural: "samples"}),
	content.MustDeclareGlobal[Footer](content.Options{Public: true}),
	content.MustDeclareGlobal[Vault](content.Options{}),
	content.MustDeclare[Writer](content.Options{Plural: "writers", Public: true}),
	content.MustDeclare[Tale](content.Options{Plural: "tales", Public: true}),
	content.MustDeclareTaxonomy[Mood](content.Options{Plural: "moods", Public: true}),
	content.MustDeclare[Song](content.Options{Plural: "songs", Public: true}),
	content.MustDeclare[Poster](content.Options{Plural: "posters", Public: true}),
	content.MustDeclare[Layout](content.Options{Plural: "layouts", Blocks: []string{"panel"}}),
).WithBlocks(Blocks)

type Article struct {
	Views  int64      `json:"views"`
	Rating *float64   `json:"rating"`
	Status string     `json:"status" options:"draft,live"`
	Done   *bool      `json:"done"`
	Day    *date.Date `json:"day" cms:"localized"`
	At     *time.Time `json:"at"`
	Body   *string    `json:"body" cms:"textarea,localized"`
}

type BlogPost struct {
	Budget *int64 `json:"budget" cms:"internal"`
}

type Note struct{}

type Memo struct {
	Code *string `json:"code" cms:"internal"`
}

type Sample struct {
	Code   *string    `json:"code" max:"8"`
	Count  *int64     `json:"count" min:"-5"`
	Score  *float64   `json:"score"`
	Weight float64    `json:"weight" default:"1.5"`
	Active bool       `json:"active"`
	Day    *date.Date `json:"day" cms:"localized"`
	At     *time.Time `json:"at"`
	Notes  *string    `json:"notes" cms:"textarea,localized"`
}

// Footer has a localized required field and a shared one without a default, so a
// first write has to give both, and a shared one with, so it does not.
type Footer struct {
	Line   string  `json:"line" cms:"localized"`
	Note   *string `json:"note" cms:"localized"`
	Email  string  `json:"email"`
	Rows   int64   `json:"rows" default:"3"`
	Hidden *string `json:"hidden" cms:"internal"`
}

// Vault is private and has no shared field.
type Vault struct {
	Text *string           `json:"text" cms:"localized"`
	Lead *content.Ref      `json:"lead" to:"writer" cms:"localized"`
	Body *content.Document `json:"body" cms:"localized"`
}

// Writer and Tale relate to each other, and to a field not everyone sees.
type Writer struct {
	Mentor *content.Ref `json:"mentor" to:"writer"`
}

type Tale struct {
	Editors *[]content.Ref `json:"editors" to:"writer"`
	Refs    *[]content.Ref `json:"refs" to:"writer,tale"`
	Source  *content.Ref   `json:"source" to:"writer" cms:"internal"`
}

// Poster holds an image and a document.
type Poster struct {
	Picture *content.ImageID `json:"picture" sizes:"thumb:40x40"`
	Sheet   *content.FileID  `json:"sheet" accept:"txt"`
}

// Layout holds panels, which hold panels and text.
type Layout struct{}

type Panel struct {
	Note    *string           `json:"note"`
	Writer  *content.Ref      `json:"writer" to:"writer"`
	Picture *content.ImageID  `json:"picture" sizes:"thumb:40x40"`
	Body    *content.Document `json:"body"`
}

// Mood is a taxonomy, and Song holds its terms.
type Mood struct{}

type Song struct {
	Moods []content.Ref `json:"moods" of:"mood"`
}

func New(t testing.TB, with ...laraveltest.Option) *laraveltest.Client {
	return NewListening(t, nil, with...)
}

// NewListening is New with every query the app makes handed to listener.
func NewListening(t testing.TB, listener db.Listener, with ...laraveltest.Option) *laraveltest.Client {
	with = append([]laraveltest.Option{
		laraveltest.Env(map[string]string{
			"APP_ENV":           "testing",
			"APP_DEBUG":         "true",
			"OTEL_SDK_DISABLED": "true",
			// Signs the addresses of restricted files; a new one each run.
			"APP_KEY": crypt.GenerateKey(crypt.AES256CBC),
		}),
		laraveltest.RefreshDatabase,
		laraveltest.FakeDisk(actions.MediaDisk),
	}, with...)

	// The app has no migrations. The test database gets its tables from one, so
	// they exist before the transaction each test rolls back.
	options := bootstrap.Options()
	options.QueryListener = listener
	options.Migrations = []db.Migration{{Name: "2026_12_07_000000_sync_test_types", Run: func(ctx context.Context) error {
		_, err := actions.Sync(ctx, Types)

		return err
	}}}

	client := laraveltest.New(t, options, with...)
	services.From(client.Context()).Types = Types
	services.From(client.Context()).Locales = Locales

	return client
}
