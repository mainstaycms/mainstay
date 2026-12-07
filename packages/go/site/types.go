// Package site declares this site's content types. These are the three of
// contract/fixtures/seed.json: a real site replaces this file with its own,
// then runs mainstay:sync.
package site

import (
	"time"

	"go.laravel.com/date"

	"mainstay/content"
)

var Types = content.NewTypes(
	content.MustDeclare[Article](),
	content.MustDeclare[BlogPost](),
	content.MustDeclare[Note](),
)

type Article struct {
	Slug        string     `json:"slug"`
	Blurb       *string    `json:"blurb"`
	Body        *string    `json:"body" cms:"textarea"`
	Views       int64      `json:"views"`
	Rating      *float64   `json:"rating"`
	Featured    bool       `json:"featured"`
	Reviewed    *bool      `json:"reviewed"`
	PublishedOn *date.Date `json:"publishedOn"`
	PublishedAt *time.Time `json:"publishedAt"`
	Status      string     `json:"status" options:"draft,live,archived"`
}

type BlogPost struct {
	Slug   string `json:"slug"`
	Words  *int64 `json:"words"`
	Pinned bool   `json:"pinned"`
}

type Note struct {
	Text *string `json:"text" cms:"textarea"`
}
