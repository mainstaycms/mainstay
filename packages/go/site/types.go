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

// Prefixes is where each content locale is served: "" for the root.
var Prefixes = map[string]string{"en": "", "nl": "/nl"}

// Blocks are the site's blocks, which a type names by handle.
var Blocks = content.NewBlocks(
	content.MustDeclareBlock[Hero](content.BlockOptions{}),
	content.MustDeclareBlock[Tile](content.BlockOptions{}),
	content.MustDeclareBlock[Figure](content.BlockOptions{}),
	content.MustDeclareBlock[Callout](content.BlockOptions{}),
	content.MustDeclareBlock[Grid](content.BlockOptions{Blocks: []string{"tile"}}),
	content.MustDeclareBlock[Column](content.BlockOptions{Blocks: []string{"tile", "figure", "callout", "column"}, Text: true}),
)

// pageBlocks are what a landing and a showcase take at their top level.
var pageBlocks = []string{"hero", "grid", "column", "figure", "callout"}

var Types = content.NewTypes(
	content.MustDeclare[Article](content.Options{Plural: "articles", Public: true}),
	content.MustDeclare[BlogPost](content.Options{Plural: "blog_posts", Public: true}),
	content.MustDeclare[Note](content.Options{Plural: "notes", Public: true}),
	content.MustDeclare[Memo](content.Options{Plural: "memos"}),
	content.MustDeclare[Sample](content.Options{Plural: "samples", Public: true}),
	content.MustDeclare[Scrap](content.Options{Plural: "scraps"}),
	content.MustDeclareGlobal[Banner](content.Options{Public: true}),
	content.MustDeclareGlobal[Vault](content.Options{}),
	content.MustDeclare[Person](content.Options{Plural: "people", Public: true}),
	content.MustDeclare[Dossier](content.Options{Plural: "dossiers"}),
	content.MustDeclare[Story](content.Options{Plural: "stories", Public: true}),
	content.MustDeclare[Link](content.Options{Plural: "links", Public: true}),
	content.MustDeclareGlobal[Board](content.Options{Public: true}),
	content.MustDeclareTaxonomy[Tag](content.Options{Plural: "tags", Public: true}),
	content.MustDeclareTaxonomy[Topic](content.Options{Plural: "topics"}),
	content.MustDeclareTaxonomy[Label](content.Options{Plural: "labels", Public: true}),
	content.MustDeclare[Guide](content.Options{Plural: "guides", Public: true}),
	content.MustDeclare[Card](content.Options{Plural: "cards", Public: true}),
	content.MustDeclare[Essay](content.Options{Plural: "essays", Public: true}),
	content.MustDeclareGlobal[Notice](content.Options{Public: true}),
	content.MustDeclareGlobal[Ticker](content.Options{Public: true}),
	content.MustDeclare[Page](content.Options{Plural: "pages", Public: true, Route: content.Route{
		ByLocale: map[string]string{"en": "/{section}/{slug}", "nl": "/{section}/pagina/{slug}"},
	}}),
	content.MustDeclare[Brief](content.Options{Plural: "briefs", Route: content.Route{Every: "/news/about"}}),
	content.MustDeclare[Album](content.Options{Plural: "albums", Public: true}),
	content.MustDeclare[Gallery](content.Options{Plural: "galleries", Public: true}),
	content.MustDeclareGlobal[Emblem](content.Options{Public: true}),
	content.MustDeclare[Landing](content.Options{Plural: "landings", Public: true, Blocks: pageBlocks, Route: content.Route{Every: "/landing/{slug}"}}),
	content.MustDeclare[Showcase](content.Options{Plural: "showcases", Public: true, Blocks: pageBlocks, Heading: "Showcases"}),
	content.MustDeclareGlobal[Slogan](content.Options{Public: true}),
).WithBlocks(Blocks)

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

// Sample and Scrap have no entries in the seed: the contract suite creates in them.
type Sample struct {
	Code     string     `json:"code" max:"8"`
	Caption  *string    `json:"caption" cms:"localized"`
	Notes    *string    `json:"notes" cms:"textarea,localized"`
	Motto    *string    `json:"motto" cms:"localized" default:"hello"`
	Quantity int64      `json:"quantity" min:"1" max:"10"`
	Rank     *int64     `json:"rank"`
	Score    *float64   `json:"score" min:"-1.5" max:"99.5"`
	Weight   float64    `json:"weight" default:"1.5"`
	Active   bool       `json:"active"`
	Checked  *bool      `json:"checked"`
	Day      *date.Date `json:"day" cms:"localized"`
	At       *time.Time `json:"at"`
	Size     string     `json:"size" options:"s,m,l" default:"m"`
	Tone     *string    `json:"tone" options:"warm,cool" default:"warm"`
	Secret   *string    `json:"secret" cms:"internal"`
	Tier     int64      `json:"tier" default:"3" cms:"internal"`
}

type Scrap struct {
	Text *string `json:"text" cms:"textarea,localized"`
}

// Banner and Vault are globals the contract suite writes: the seed leaves them unwritten.
type Banner struct {
	Heading  string     `json:"heading" cms:"localized"`
	Code     string     `json:"code" max:"8"`
	Caption  *string    `json:"caption" cms:"localized"`
	Notes    *string    `json:"notes" cms:"textarea,localized"`
	Motto    *string    `json:"motto" cms:"localized" default:"hello"`
	Quantity int64      `json:"quantity" min:"1" max:"10"`
	Rank     *int64     `json:"rank"`
	Score    *float64   `json:"score" min:"-1.5" max:"99.5"`
	Weight   float64    `json:"weight" default:"1.5"`
	Active   bool       `json:"active"`
	Checked  *bool      `json:"checked"`
	Day      *date.Date `json:"day" cms:"localized"`
	At       *time.Time `json:"at"`
	Size     string     `json:"size" options:"s,m,l" default:"m"`
	Tone     *string    `json:"tone" options:"warm,cool" default:"warm"`
	Secret   *string    `json:"secret" cms:"internal"`
	Tier     int64      `json:"tier" default:"3" cms:"internal"`
}

type Vault struct {
	Text   *string `json:"text" cms:"textarea,localized"`
	Secret *string `json:"secret" cms:"internal"`
}

type Person struct {
	Bio    *string      `json:"bio" cms:"textarea,localized"`
	Rate   int64        `json:"rate" cms:"internal"`
	Mentor *content.Ref `json:"mentor" to:"person"`
}

type Dossier struct {
	Code   string  `json:"code"`
	Secret *string `json:"secret" cms:"internal"`
}

type Story struct {
	Author  *content.Ref   `json:"author" to:"person"`
	Editors *[]content.Ref `json:"editors" to:"person"`
	File    *content.Ref   `json:"file" to:"dossier"`
	Refs    *[]content.Ref `json:"refs" to:"person,story"`
}

// Link and Board are written by the contract suite: the seed leaves them empty.
type Link struct {
	Lead   content.Ref    `json:"lead" to:"sample"`
	Either *content.Ref   `json:"either" to:"sample,scrap"`
	Many   *[]content.Ref `json:"many" to:"sample"`
	Mixed  *[]content.Ref `json:"mixed" to:"sample,scrap"`
}

type Board struct {
	Lead  *content.Ref  `json:"lead" to:"sample" cms:"localized"`
	Picks []content.Ref `json:"picks" to:"sample,scrap"`
}

type Tag struct {
	Slug *string `json:"slug" cms:"localized"`
	Note *string `json:"note" cms:"internal"`
}

type Topic struct{}

// Label and Card are written by the contract suite: the seed leaves them empty.
type Label struct{}

type Guide struct {
	Tags   *[]content.Ref `json:"tags" of:"tag"`
	Topics *[]content.Ref `json:"topics" of:"topic"`
}

type Card struct {
	Tags   *[]content.Ref `json:"tags" of:"tag"`
	Labels []content.Ref  `json:"labels" of:"label"`
}

// Essay and Notice are written by the contract suite: the seed holds one essay,
// whose lede is no document, and no notice.
type Essay struct {
	Lede content.Document `json:"lede"`
}

type Notice struct {
	Body *content.Document `json:"body" cms:"localized"`
}

// Ticker is the global the contract suite drafts and publishes.
type Ticker struct {
	Headline string  `json:"headline" cms:"localized"`
	Code     *string `json:"code"`
	Secret   *string `json:"secret" cms:"internal"`
}

// Page and Brief have paths, and no entries in the seed: the contract suite writes them.
type Page struct {
	Section string       `json:"section"`
	Slug    string       `json:"slug" cms:"localized"`
	Parent  *content.Ref `json:"parent" to:"page"`
}

type Brief struct{}

// Album is what the contract suite reads images and files through.
type Album struct {
	Cover    *content.ImageID `json:"cover" sizes:"square:120x120,wide:300,huge:1200x400"`
	Backdrop *content.ImageID `json:"backdrop" cms:"localized" sizes:"thumb:160x90"`
	Leaflet  *content.FileID  `json:"leaflet"`
	Proof    *content.ImageID `json:"proof" cms:"internal" sizes:"thumb:160x90"`
}

// Slogan is the global the contract suite writes over MCP: the seed leaves it unwritten.
type Slogan struct {
	Line string `json:"line" cms:"localized"`
}

// Gallery and Emblem are written by the contract suite: the seed leaves them empty.
type Gallery struct {
	Photo      content.ImageID  `json:"photo" sizes:"thumb:160x90"`
	Snap       *content.ImageID `json:"snap" cms:"localized" sizes:"thumb:160x90"`
	Paper      *content.FileID  `json:"paper" accept:"pdf"`
	Attachment *content.FileID  `json:"attachment"`
	Album      *content.Ref     `json:"album" to:"album"`
}

type Emblem struct {
	Logo  *content.ImageID `json:"logo" sizes:"thumb:160x90"`
	Sheet *content.FileID  `json:"sheet"`
}

type Hero struct {
	Headline string  `json:"headline" max:"40"`
	Intro    *string `json:"intro" cms:"textarea"`
	Tone     string  `json:"tone" options:"light,dark" default:"light"`
	Wide     bool    `json:"wide" default:"false"`
}

type Tile struct {
	Title  string         `json:"title"`
	Span   int64          `json:"span" min:"1" max:"4" default:"1"`
	Weight *float64       `json:"weight" min:"0" max:"10"`
	Day    *date.Date     `json:"day"`
	At     *time.Time     `json:"at"`
	Person *content.Ref   `json:"person" to:"person"`
	Refs   *[]content.Ref `json:"refs" to:"person,dossier"`
	Sample *content.Ref   `json:"sample" to:"sample"`
}

type Figure struct {
	Photo      content.ImageID `json:"photo" sizes:"strip:200x50"`
	Caption    *string         `json:"caption"`
	Attachment *content.FileID `json:"attachment" accept:"pdf"`
}

type Callout struct {
	Body *content.Document `json:"body"`
}

type Grid struct {
	Columns int64 `json:"columns" min:"1" max:"6" default:"3"`
}

type Column struct{}

// Landing is written by the contract suite: the seed leaves it empty.
type Landing struct {
	Slug string `json:"slug" cms:"localized"`
}

// Showcase is seeded with blocks, some written around the API.
type Showcase struct{}
