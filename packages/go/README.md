# Mainstay, Go

Slices 1 to 4 of Mainstay as a native app on [Laravel for Go](https://laravel.com/go/docs): the content
API of `contract/api.openapi.yaml` (read-only entries, scalar fields, locales, API tokens, `where`
filtering), mounted at `/api/mainstay`. It passes the black-box suite in `contract/suite`.

## Run it

`DATABASE_URL` picks the database: `postgres://`, `mysql://` or `sqlite:`.

```
DATABASE_URL=sqlite:storage/database.sqlite SERVER_PORT=8080 APP_URL=http://127.0.0.1:8080 \
  go run . mainstay:sync
go run . mainstay:seed ../../contract/fixtures/seed.json
go run .
```

(with the same environment for all three, or a `.env` file).

Tests (`go test ./...`) run on the database `DATABASE_URL` names. On PostgreSQL and MySQL the
framework makes its own `_test_N` databases beside it, so the user must be allowed to create
databases; on SQLite they run in memory.

The contract suite, from the repository root:

```
MAINSTAY_BASE_URL=http://127.0.0.1:8080/api/mainstay pnpm exec vitest run --config contract/suite/vitest.config.ts
```

With `MAINSTAY_TOKEN_COMMAND` set to a command line that runs `mainstay:token` against the same
database, the suite checks that command too, and writes tokens.

## Access

Without a token only public types are read. A request with `Authorization: Bearer <secret>` reads
every type, and a type's internal fields where the token and its account may both edit it; a secret
that is not stored is a 401. `contract/content-model.md` ("Access") has the rules, and `access/`
is the one package that applies them.

```
go run . mainstay:token editor@example.com "deploy script" --capability=edit_articles
```

The secret is the last line of output and is shown only then; the database holds its SHA-384.
There is no command yet to create accounts or roles, or to revoke a token (delete its row in
`mainstay_tokens`). The only way to get accounts is `mainstay:seed`, whose fixture secrets are
public: never load it into anything real.

## Filtering

`GET /entries/{type}?where={"status":"live","views":{">":10}}` lists the entries that meet every
condition; `contract/content-model.md` ("Where") has the rules. A value that is not of its key's
JSON type is a 422, and so are a repeated name, a text holding a NUL byte, a date or moment before
the year 1000, an integer outside the signed 64-bit range, `where[..]` and `where` given twice. One
`where` holds at most 16384 bytes once URL-decoded and trimmed, 100 conditions (an operator on a
key) and 1000 values (nulls and the elements of lists included); past any of these it is a 422. A request line near 1 MB never reaches the app: Go's
server answers it 431 in plain text.

## Locales

The content locales are `site.Locales` in `site/types.go`, the default first: `en` and `nl`.
`?locale=` picks the one an entry is read in; an entry exists only in the locales it is written in,
with no fallback.

## Content types

A type is a Go struct. This site's are in `site/types.go`, which a real site replaces:

```go
var Types = content.NewTypes(
	content.MustDeclare[BlogPost](content.Options{Plural: "blog_posts", Public: true}),
)

type BlogPost struct {
	Slug    string     `json:"slug"`
	Summary *string    `json:"summary" cms:"textarea,localized"`
	Status  string     `json:"status" options:"draft,live"`
	SentAt  *time.Time `json:"sentAt"`
	Budget  *int64     `json:"budget" cms:"internal"`
}
```

The struct's name gives the handle (`blog_post`) and label (`Blog Post`); the `json` tag names
the field. `string` is text, `int`/`int64` integer, `float64` number, `bool` boolean,
`date.Date` date, `time.Time` moment. A pointer is optional. `cms:"textarea"` is unbounded text,
`options:"a,b"` a select, `cms:"localized"` a value per locale. `title` is implicit, required
and localized. `cms:"internal"` shows a field only to who may edit the type. `Plural` names the
type's capabilities (`edit_<plural>`), and a type is private unless `Public` is set. A declaration
no app could store panics at startup.

## How content is stored

A table per type, as in PHP: `<handle>` with `id`, a column per shared field, `created_at` and
`updated_at`, and `<handle>_locales` with `id`, `parent_id`, `locale` (unique together with
`parent_id`) and a column per localized field. Columns are the field names in snake_case. There
are no migrations.

`mainstay:sync` also creates `mainstay_roles`, `mainstay_users` and `mainstay_tokens` where they are
missing, and does not compare ones that exist.

`mainstay:sync` creates the tables and columns the declarations lack. It never drops anything:
a type or field no longer declared keeps its table or column. Before changing anything it compares
every existing column's type and nullability, and the locales table's unique index and foreign
key, and fails naming each difference. It also refuses a required field added to a table that has
rows, and a field whose `localized` changed. PostgreSQL and SQLite apply a sync in one
transaction; on MySQL a statement that fails leaves the earlier ones applied, and a half-made table may then need repair by hand.

`mainstay:seed` loads the entries, roles, accounts and tokens of a seed file, replacing those there, and refuses a file whose
locale or type list is not the declared one.

A sort or a condition on a field is unindexed. Text order and equality are the database's collation.
