// Package site declares this site's content locales and types. These are those
// of contract/fixtures/seed.json: a real site replaces this file with its own,
// then runs mainstay:sync.
package site

import (
	"time"

	"go.laravel.com/date"

	"mainstay/content"
)

// Locales are the content locales, the default one first.
var Locales = content.NewLocales("en", "nl")

var Types = content.NewTypes(
	content.MustDeclare[Article](content.Options{Plural: "articles", Public: true}),
	content.MustDeclare[BlogPost](content.Options{Plural: "blog_posts", Public: true}),
	content.MustDeclare[Note](content.Options{Plural: "notes", Public: true}),
	content.MustDeclare[Memo](content.Options{Plural: "memos"}),
)

type Article struct {
	Slug        string     `json:"slug" cms:"localized"`
	Blurb       *string    `json:"blurb" cms:"localized"`
	Body        *string    `json:"body" cms:"textarea,localized"`
	Views       int64      `json:"views"`
	Rating      *float64   `json:"rating"`
	Featured    bool       `json:"featured"`
	Reviewed    *bool      `json:"reviewed"`
	PublishedOn *date.Date `json:"publishedOn" cms:"localized"`
	PublishedAt *time.Time `json:"publishedAt"`
	Status      string     `json:"status" options:"draft,live,archived"`
}

type BlogPost struct {
	Slug   string `json:"slug"`
	Words  *int64 `json:"words"`
	Pinned bool   `json:"pinned"`

	EditorNote *string `json:"editorNote" cms:"textarea,localized,internal"`
	Budget     int64   `json:"budget" cms:"internal"`
}

type Note struct {
	Text *string `json:"text" cms:"textarea,localized"`
}

type Memo struct {
	Body       *string `json:"body" cms:"textarea,localized"`
	Audience   string  `json:"audience" options:"staff,board"`
	SecretCode *string `json:"secretCode" cms:"internal"`
}
