# Mainstay, Go

Slices 1 to 18 of Mainstay as a native app on [Laravel for Go](https://laravel.com/go/docs): the content
API of `contract/api.openapi.yaml` (entries with scalar fields, locales, API tokens, `where`
filtering, creating, updating, translating and trashing entries, reading and writing globals, relations between entries and
`depth`, taxonomies and terms fields, rich text, drafts and publishing, paths, images and files, blocks, the JSON Schema of what a caller is handed, the MCP endpoint), mounted at
`/api/mainstay`, with the media routes at `/media`, and the admin's identity (who signs in, and how) and frame (its layout, navigation, dashboard shell, settings screen and account page) under `/admin`. It
passes the black-box suites in `contract/suite` and `contract/suite-admin`.

## Run it

`DATABASE_URL` picks the database: `postgres://`, `mysql://` or `sqlite:`.

Signed addresses of restricted files, and the admin's cookies, need `APP_KEY`: `go run . key:generate` writes a random one to
`.env`, which is not committed (with `DATABASE_URL` set: the admin's sessions are kept in the database, so every command
wants one). Without one of 32 random bytes (`APP_PREVIOUS_KEYS` likewise) every
request but `/up` is a 500, with the reason in the log, and nothing is read or written. Commands run. A
key that is set but not the cipher's length stops `serve` before it listens.

```
DATABASE_URL=sqlite:storage/database.sqlite SERVER_PORT=8080 APP_URL=http://127.0.0.1:8080 \
  go run . mainstay:sync
go run . mainstay:seed ../../contract/fixtures/seed.json ../../contract/fixtures/identity.json
go run .
```

(with the same environment for all three, or a `.env` file).

Tests (`go test ./...`) run on the database `DATABASE_URL` names. On PostgreSQL and MySQL the
framework makes its own `_test_N` databases beside it, so the user must be allowed to create
databases; on SQLite they run in memory.

The admin draws its stylesheet and script from the shared build, `packages/cms/dist`, which `go:embed` cannot reach from this
folder: the app reads it from the folder `MAINSTAY_DIST` names (default `../cms/dist`, which is right when it runs from
`packages/go`; set it when it runs from elsewhere or from a container without the repository) and serves it unchanged at
`/vendor/mainstay/`. The admin suite, from the repository root, with the mail sink's port the app is configured to send to
(`MAIL_PORT`) and `APP_URL` the origin of the admin's address:

```
MAINSTAY_ADMIN_URL=http://127.0.0.1:8080/admin MAINSTAY_SMTP_PORT=2525 pnpm exec vitest run --config contract/suite-admin/vitest.config.ts
```

It signs in, changes passwords, names and emails and locks accounts, so seed again and restart the app before each run (the
sessions and throttles are kept in the database and in memory).

The contract suite, from the repository root. It creates, updates and trashes entries in `sample`, `scrap`, `link`, `card`,
`page`, `brief` and `label` and writes
globals the seed leaves unwritten (`essay`, `notice`, `ticker`, `emblem` and `slogan` included) and entries in `gallery`, and saves, publishes and
discards drafts, so seed again before each run:

```
MAINSTAY_BASE_URL=http://127.0.0.1:8080/api/mainstay pnpm exec vitest run --config contract/suite/vitest.config.ts
```

With `MAINSTAY_TOKEN_COMMAND` set to a command line that runs `mainstay:token` against the same
database, the suite checks that command too, and writes tokens.

## Access

Without a token only public types are read and nothing is written. A request with
`Authorization: Bearer <secret>` reads every type, and a type's internal fields where the token and
its account may both edit it; it creates where they may both edit and publish it, updates where they
may also edit it once published (and edit others' entries, for an entry another account created), and
trashes where they may delete it (and delete others'), and writes a global where they may edit and publish it. Each verb is judged apart.
A taxonomy's terms are the exception ("Taxonomies"). A secret that is
not stored is a 401. `contract/content-model.md` ("Access") has the rules, and `access/`
is the one package that applies them.

```
go run . mainstay:token editor@example.com "deploy script" --capability=edit_articles
```

The secret is the last line of output and is shown only then; the database holds its SHA-384.
There is no command yet to create accounts or roles, or to revoke a token (delete its row in
`mainstay_tokens`). The only way to get accounts is `mainstay:seed`, whose fixture secrets are
public: never load it into anything real.

## Media

An image field is a `content.ImageID` tagged with its sizes, `sizes:"square:120x120,wide:300"`, and a file
field a `content.FileID`, of any document or those of `accept:"pdf,txt"`; a pointer is optional. Both are
written as an item's id. `contract/content-model.md` ("Media") has the rules.

Files live on the `media` disk, `storage/app/media`, which has no mount: `originals/`, which no route reads,
as they keep EXIF and GPS, `copies/` and `documents/`. `GET /media/{file}` serves a public item and
`GET /media/s/{file}?expires=&signature=` any item to who holds an address the app signed, for an hour, with
HMAC-SHA256 by `APP_KEY` over the path and the expiry. A name is compared with the files there are for the
item of its hash, so no request makes a path. Back up and share the disk with the database: an app on a
second machine needs the same files and the same `APP_KEY`.

Every copy (AVIF and WebP, without metadata) is written when the item is stored, never by a request. After
declaring or changing a size, run `mainstay:sync`, which writes the copies that are missing. Copies of a size
no longer declared stay on disk and are a 404. Nothing in this API uploads: items come from `mainstay:seed`.
Encoding and decoding are pure Go (`golang.org/x/image`, `github.com/deepteams/webp`,
`github.com/gen2brain/gav1d`), with no cgo and no system library.

## Filtering

`GET /entries/{type}?where={"status":"live","views":{">":10}}` lists the entries that meet every
condition; `contract/content-model.md` ("Where") has the rules. A value that is not of its key's
JSON type is a 422, and so are a repeated name, a text holding a NUL byte, a date or moment before
the year 1000, an integer outside the signed 64-bit range, `where[..]` and `where` given twice. One
`where` holds at most 16384 bytes once URL-decoded and trimmed, 100 conditions (an operator on a
key) and 1000 values (nulls and the elements of lists included); past any of these it is a 422. A request line near 1 MB never reaches the app: Go's
server answers it 431 in plain text.

## Creating

`POST /entries/{type}` with `{"data": {...}, "locale": "nl"}` as `application/json` writes an entry
in one locale and answers it with a 201; `contract/content-model.md` ("Create") has the rules. The
caller is judged before the body is read. The entry and its translation are written in one
transaction. A body past 1 MiB is a 413; Go's server may close the connection on a client still
sending a much longer one before it reads the answer. A moment outside the years 1000 to 9999 in UTC
is a 422, and a fraction of a second is cut off first, so `9999-12-31T23:59:59.9Z` is taken. A
textarea is bounded by the body alone.

## Updating and trashing

`PATCH /entries/{type}/{id}` with `{"data": {...}, "locale": "nl"}` writes only the fields it names
and answers the entry with a 200; named with a locale the entry is not written in, it adds that
translation, each localized field left out holding what a create gives it. `DELETE /entries/{type}/{id}`
trashes the entry in every locale and answers 204. `contract/content-model.md` ("Update", "Delete") has
the rules. As for a create, the caller is judged before the body is read, by the entry's owner, the
account that created it (`owner_id`; none for a seeded entry, which is another account's to every
account). The one look at a body ahead of that is the contract's own order: an entry not written in the
default locale is a 404 to an update that names no locale, so for such an entry the body is peeked at
for its locale alone, and one that cannot be read names none.

A write takes the entry's row first (`UPDATE ... WHERE deleted_at IS NULL`), checks the targets it newly names,
writes its fields with a stamp read once it holds the row, then writes its translation,
in one transaction, so racing writers queue in one order and cannot deadlock. Only the named columns are
written, never a row read earlier, so updates of different fields all survive. A translation is added with
an ignored insert on the unique `(parent_id, locale)`, so of several requests adding it one inserts it and
the rest update it. An update or delete that finds the entry trashed is a 404 and revives nothing. SQLite
runs its transactions as `BEGIN IMMEDIATE` and waits five seconds for the lock, which the framework's
driver sets, so parallel writers wait their turn and are not answered "database is locked".

Trashing sets `deleted_at` and keeps the row, so an id is never given to another entry, whatever the
database and whether or not it was the highest. Nothing in this API shows a trashed entry; restoring and
deleting for good are a later slice. `owner_id` holds no foreign key: deleting an account (there is
no command for it) leaves its entries owned by an id that no account has.

The router would parse a JSON body, and answer a malformed one, before the handler could refuse the
caller, so `middleware.LeaveBodyUnread` marks the create route as reading its own. The framework's
`SpoofMethods` is removed: there are no HTML forms here.

## Globals

A global is a type with one record, such as a site's footer, declared beside the entry types with
`content.MustDeclareGlobal[Footer](content.Options{Public: true})`. It has no title and no plural, its
handle shares the entry types' namespace, and `GET /types` describes it with `"shape": "global"`.
`GET /globals/{type}?locale=` reads it in one locale, and a global not written in that locale is a 404, with no
fallback. `PUT /globals/{type}` with `{"data": {...}, "locale": "nl"}` is a merge, as a `PATCH` of an
entry is: only the fields given change, and a locale it is not written in is added, the global with it where it
was never written, each field left out holding what a create gives it. So a first write names its locale, and a
`PUT` without one never writes anything new. `contract/content-model.md` ("Globals") has the rules.

Who may write is decided before the body is read: a token whose account, through it, holds `edit_<handle>` and
`publish_<handle>` (or `edit_globals` and `publish_globals`), each judged apart as for an entry; the entry forms
count for nothing here, and no account owns a global. An internal field is seen through `edit_<handle>`. A
body is read after that, and a body past 1 MiB is a 413 before a missing locale is a 404.

The table of a global holds one row, since every write names its `site_id`, which is unique. The first
write inserts the record with an upsert that changes nothing, so racing first writes make one record with one
id and queue on its row; every other write takes the row with `SELECT ... FOR UPDATE`. Then, in the one
transaction, the fields given are written (never a row read earlier, so writes of other fields all survive), the
locale is added with an ignored insert on the unique `(parent_id, locale)` if it is not there, and `updated_at` is
stamped with the later of the clock and what the record holds, so it never goes back. A write that fails
leaves a global that was never written unwritten. A deadlock the database cancels is retried, twelve attempts in all.

## Relations

A relation points at other entries: `content.Ref` (one) or `[]content.Ref` (a list), `to:"person,story"` naming
the target types. `?depth=` on a read of entries or a global embeds the targets that many levels (default 1, at
most 1 for nobody and 3 for a token); a write answers at depth 1. A target the reader may not read, trashed, not
written in the locale or never there stays the same bare reference. `contract/content-model.md` ("Relations")
has the rules.

A relation to one entry of one type is its id in a `bigint` column, the only kind of relation `where` takes. A list, and a
relation to several types, is JSON in an unbounded text column. Nothing is a foreign key, so trashing a target
changes no referrer. A write checks every reference the field does not already hold, inside its transaction and
without locking the target: a target trashed meanwhile leaves what a trash just after the write would.

A read takes one query per level and target type, and a write one per target type, however many references there
are. Their ids are bound as one JSON parameter that the database reads as a table (`json_each`,
`json_array_elements_text`, `json_table`), as a list may be longer than a statement takes parameters. Nothing
limits a list but the 1 MiB body, nor the size of an answer: long lists read to depth 3 can be very large.

## Taxonomies

A taxonomy is declared with `content.MustDeclareTaxonomy[Tag](content.Options{Plural: "tags", Public: true})`. It is
an entry type in every way, its terms read and written over `/entries/tag`, but one capability writes them and shows
their internal fields: `manage_tags`, or `manage_terms` for every taxonomy. Whose term it is never matters, and the
entry capabilities count for nothing there. Tagging an entry is a write of the entry and needs no `manage`.

An entry type holds terms in a `[]content.Ref` tagged `of:"tag"`, one field per taxonomy; a global holds none. It
is a list relation to the taxonomy ("Relations"): the same column, embedding and check of newly named targets, with
no limit on its length but the body's. Trashing a term writes no entry: each keeps its id, which is never embedded,
and an update may give it back. `where` takes `=` and `in` on a terms field and finds the entries holding a term that
is not trashed, whether or not it is written in the locale listed; a sort does not take it. Those listings read every
entry's list, as no index serves them. `contract/content-model.md` ("Taxonomies") has the rules.

## Rich text

A `content.Document` field (a `*content.Document` where optional) holds a ProseMirror document, and every entry
type and taxonomy has an implicit one, `content`, optional and localized. `contract/content-model.md` ("Rich
text") has the schema. It is closed, as this is where stored script would get in: `content/richtext.go` is its
one check, and anything it does not name is a 422. Documents are data: nothing here renders them, and a reader
that does must escape the text and the hrefs.

What is checked is what is stored: the bytes of the document as the body held them, in an unbounded text column,
since the databases' JSON types reorder members, rewrite numbers or refuse a NUL or a depth. The framework's
encoder compacts an answer and may write a string's escapes its own way; members keep their order and numbers
their digits. A body with a name twice anywhere is refused whole. A document nesting more than 4500 nodes is a
422, as the encoder could not store a draft of it; below that only the body's 1 MiB limits one, and a listing of such
documents is as large as they are together. Rich text is no `where` or `sort` key.

## Blocks

A site block is a Go struct, declared like a type and named by handle where it may stand. `contract/content-model.md`
("Blocks") has the rules.

```go
var Blocks = content.NewBlocks(
	content.MustDeclareBlock[Hero](content.BlockOptions{}),
	content.MustDeclareBlock[Column](content.BlockOptions{Blocks: []string{"hero", "column"}, Text: true}),
)

var Types = content.NewTypes(
	content.MustDeclare[Landing](content.Options{Plural: "landings", Blocks: []string{"hero", "column"}}),
).WithBlocks(Blocks)
```

A block's fields are a type's, without `localized`, `internal`, terms or the name `id`. Only an entry type's
`content` holds blocks. A write refuses anything not declared, and two blocks with one id; a block without an id
is given one. The text around and inside blocks is stored byte for byte, and each block's data with every
declared field. A read leaves out what no write stores, so declarations can change under stored content: a removed
block or field is not there, and an added field reads its default or empty. `mainstay:seed` stores a seed's
blocks as given. A content with blocks holds at most 2048
arrays and objects one inside another, as it is stored, which is about a thousand blocks inside each other.
Images of block fields are copied like any other. A read takes no query per block, but nothing limits how often
blocks name one target, so an answer embeds it that often.

## Drafts

A draft holds changes to an entry or a global that are not live yet, saved with `POST /drafts`, read with
`GET /drafts/{id}` or `GET /drafts?type=&entry=`, put live by `POST /drafts/{id}/publish` and dropped by
`DELETE /drafts/{id}`. `contract/content-model.md` ("Drafts") has the rules. No other route reads drafts:
they are rows of `mainstay_drafts` alone, which no content query joins.

Saving, reading and discarding need what `access.Caller.AuthorizeDraft` asks (`edit`, and `edit_published`
and `edit_others` as the draft's entry asks), publishing `publish` and `edit_others`. A publisher who does
not see an internal field the draft holds is refused, and a refused publish names the fields at fault, never
a target the draft names.

A draft keeps each value as the JSON text it was saved with, so a number keeps its digits and a document its
bytes; a value equal to what is live is not kept. A required field left empty is kept empty, a boolean too;
publish refuses it, but for a boolean, which it writes as `false`. Publish judges the values by the same code as an update (`content.Type.write`).

One draft per entry and per global is a unique index on `(type, entry_id)`, 0 being the global and null an
entry not published yet. Every write of a draft takes its row first, then the entry's or the global's, so
saves merge one after another, publishes write once and the rest find nothing, and nothing deadlocks against
`PATCH`, `DELETE` or `PUT`, which never take a draft. An id is never given twice. A trashed entry's draft
stays stored and every draft route answers 404 for it. Nothing limits a draft's size or the number of
drafts but the 1 MiB body of each save.

## Paths

A type with a route gives each entry one path per locale it is written in, `uri` in its payload, and
`GET /path?uri=&locale=&depth=` finds the entry there. `contract/content-model.md` ("Paths") has the rules.

```go
content.MustDeclare[Page](content.Options{Plural: "pages", Public: true, Route: content.Route{
	ByLocale: map[string]string{"en": "/{section}/{slug}", "nl": "/{section}/pagina/{slug}"},
}})
content.MustDeclare[Brief](content.Options{Plural: "briefs", Route: content.Route{Every: "/news/about"}})
```

Where each locale is served is `site.Prefixes` in `site/types.go`: `en` at the root and `nl` under `/nl`. A path
is within its locale, the prefix left off. No path may be one the app answers: `/api/mainstay`, `/storage` and
everything under them, and `/up`, as served under the locale's prefix.

Paths are rows of `mainstay_paths`, unique on `(locale, path)`, so of writes racing for one the database lets
one have it and the rest get the 422 of a taken path. A write builds them in its transaction, a trash deletes
them.

`mainstay:sync` also builds the paths that entries of a routed type lack, such as those written before their
type had a route, the lowest id first where two want one. An entry whose path cannot be built (a value that is
no path segment, or a path that is taken, too long or answered by something else) keeps a null `uri`, and sync
names it. A write of such an entry is refused only where it adds a locale or names a field that locale's path
is built from, so other fields stay editable and each locale can be put right on its own. Each path is built in
a transaction of its own with the entry's row held, after the schema changes commit, so an entry trashed meanwhile
is left without one. Sync also deletes the paths of a type that no longer declares a route, and those of entries
that are trashed or gone. A changed pattern moves no path until the entry is written.

## Locales

The content locales are `site.Locales` in `site/types.go`, the default first: `en` and `nl`.
`?locale=` picks the one an entry is read in; an entry exists only in the locales it is written in,
with no fallback.

## The schema

`GET /schema` answers the JSON Schema 2020-12 of every payload the caller may be handed: one definition per
type it may read, at its handle, closed and requiring every key, beside `Document`, `Node`, `Image`, `ImageCopy`
and `File`. It is generated from the declared fields (`content/schema.go`), which `GET /types` describes too:
`Field.inputSchema` is what a write may give a field (`input`), and a scalar's payload is held to the same fragment,
so the two cannot drift. A relation, terms, image, file or rich text field adds what a read hands out in place of an
id (the target's definition, the image, the file, null for a rich text that holds no document). What a write takes
is not in it.

A caller is told the types it may read, and of each the internal fields it sees (`access.Caller.Views`). A
relation to several types names them in `/schema` and in a type's `input` only to a caller who may read every one:
to any other the reference's `type` is any string, which also takes the reference to a private target a read still
hands out. So the document depends only on that class of caller, and `content.Schemas` builds it once per class and
keeps the encoded bytes; a changed grant changes the class, so the next request is answered by the new one. The
answer is `Cache-Control: private, no-store`.

## MCP

`POST /api/mainstay/mcp` serves the content API to an MCP client: JSON-RPC 2.0 over the Streamable HTTP transport, on
[`github.com/modelcontextprotocol/go-sdk`](https://github.com/modelcontextprotocol/go-sdk) v1.9.1 (stateless, JSON
answers, never SSE). It serves protocol versions 2025-06-18, 2025-11-25 and 2026-07-28: the list is `servedVersions`
in `handlers/mcp/endpoint.go`, and narrowing or extending it is a change there (the SDK can only narrow its own).
There is no session, no resource, prompt, completion or subscription, and no batch; any notification is a 202.

Its fourteen tools are the REST routes by other names (`handlers/mcp/tools.go`): a tool builds the request its route
would have been sent, from its arguments, and calls that route's handler, so authentication (the same
`Authenticate`: a token that is not stored is a 401 before the body is read), capabilities, internal fields, private
types, restricted media and the strings a write strips are the route's own, with no second path to keep in step. What
the route answers (a 200 or 201 body) is the tool's `structuredContent`, and a 401, 403, 404 or 422 is a result
with `isError`, a 422's `errors` as one `key: message` line each. `tools/list` is computed for each request: the
`type` argument's `enum` is the types `GET /types` lists the caller.

The SDK sees only a message that has passed `handlers/mcp/envelope.go`, which answers what the contract fixes and the
SDK does not: a body that is not one JSON-RPC request object is a 400 with -32700 or -32600 and `"id": null` (an
array is a batch, refused whole), a body past 1 MiB a 413 (the route's limit, ahead of everything), nesting past 1000
levels a 400 (the SDK's own bound; REST takes 2048), a protocol version not served -32022, and a request for a method
that is not served -32601. A `Content-Type` other than `application/json` is a 415 with -32600, `Accept` is not looked at, and `ping` and `initialize` of the 2026-07-28 form are answered here after their headers are checked. An argument of another JSON type than the tool's schema says is a refusal naming it. Bodies
are read through a semaphore of one per processor, so a flood of large ones queues instead of piling up parse work. A
panic in a tool or in the SDK is a fault the framework reports and answers, never the end of the process.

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
	Rating  int64      `json:"rating" min:"1" max:"5" default:"3"`
}
```

The struct's name gives the handle (`blog_post`) and label (`Blog Post`); the `json` tag names
the field. `string` is text, `int`/`int64` integer, `float64` number, `bool` boolean,
`date.Date` date, `time.Time` moment, `content.Ref` and `[]content.Ref` relations ("Relations"), the latter tagged
`of:"tag"` terms ("Taxonomies"; an optional list, `*[]content.Ref`, is `[]` where nothing is
chosen), `content.Document` rich text ("Rich text"), `content.ImageID` and `content.FileID` media ("Media"). A pointer is optional. `cms:"textarea"` is unbounded text,
`options:"a,b"` a select, `cms:"localized"` a value per locale. An entry type's `title` is implicit,
required and localized, and so is its `content` field, optional ("Rich text"). `cms:"internal"` shows a field only to who may edit the type. `Plural` names the
type's capabilities (`edit_<plural>`), and a type is private unless `Public` is set. `max` on a
text is the most characters it holds (at most 255, the column's size), `min` and `max` bound an
integer or number, and `default` is stored where a create leaves the field out. An integer takes
what 32 bits hold. A declaration no app could store panics at startup.

## How content is stored

A table per type, as in PHP: `<handle>` with `id`, a column per shared field, `created_at`,
`updated_at`, `owner_id` and `deleted_at`, and `<handle>_locales` with `id`, `parent_id`, `locale` (unique together with
`parent_id`) and a column per localized field. Columns are the field names in snake_case. A global's table has
a unique `site_id` in place of `owner_id` and `deleted_at`. There are no migrations.

`mainstay:sync` also creates `mainstay_roles`, `mainstay_users`, `mainstay_tokens`,
`mainstay_password_resets`, `mainstay_sessions`, `mainstay_drafts` and
`mainstay_paths` and `mainstay_media` where they are
missing, and does not compare ones that exist. It adds the sign-in columns (`password`, `remember_token`,
`created_at`, `updated_at`) to a `mainstay_users` from before slice 17, whose accounts keep their rows and have no
password. To upgrade a database from slice 16: `migrate` (there are no migrations, so it does nothing), then `mainstay:sync`,
before the app serves a request to `/admin`.

`mainstay:sync` creates the tables and columns the declarations lack. It never drops anything:
a type or field no longer declared keeps its table or column. Before changing anything it compares
every existing column's type and nullability, and the locales table's unique index and foreign
key, and fails naming each difference. A list, a terms field, a relation to several types, rich text and a textarea share a column type, so it
does not see one declared as another, which reads then fail on. It also refuses a required field added to a table that has
rows, and a field whose `localized` changed. PostgreSQL and SQLite apply a sync in one
transaction; on MySQL a statement that fails leaves the earlier ones applied, and a half-made table may then need repair by hand.

`mainstay:seed <seed> [identity]` loads the media, entries, roles, accounts and tokens of a seed file, replacing those there
and deleting every draft and path (building the paths of the entries loaded). It reads each media file from
beside the seed file and writes its copies, and refuses a file whose
locale or type list is not the declared one. On PostgreSQL it also moves each id sequence past the
seeded ids.

A sort or a condition on a field is unindexed. Text order and equality are the database's collation.

## Identity

Under `/admin` (`services.AdminPrefix`): the sign-in form and `POST /login`, `POST /logout`, `/forgot-password`,
`/reset-password/{token}` and `POST /reset-password`, `POST /users/{id}/invite`, and `GET /admin/` naming the account
signed in. Every other path under it is a 302 to the sign-in form for a guest and a 404 for an account; the admin's screens
are later slices. `contract/identity.md` has the rules, and `contract/suite-admin` checks them.

The first account is made on the server, never over the web:

```
go run . mainstay:user ada@example.test --role=administrator --name="Ada"
```

It asks for the password twice and never takes it as an argument. `mainstay:seed` loads `contract/fixtures/identity.json` as
its second argument, hashing each plain password with a salt of its own: **never load that file into anything real**.

- **Passwords** are Argon2id at the contract's parameters (`identity/password.go`: 46 MiB, one pass, one lane, 16-byte salt,
  32-byte tag), kept as the PHC string, checked by the parameters the stored string names, compared in constant time. Nothing
  else is a password: a bcrypt hash, another Argon2 variant or version, or a string outside the bounds signs nobody in. A
  hash of other parameters signs in once and is made again. An email no account has, and an account with no password,
  cost the work of a check, so a sign-in does not tell. At most four hashes run at once (46 MiB each), so sign-ins
  cannot exhaust memory; a request waits for its turn, and gives up with its request. A password is as long as the 1 MiB
  body allows.
- **Sessions** are the framework's, in `mainstay_sessions` (`SESSION_DRIVER` is fixed to `database`), in the cookie
  `mainstay_session`; the remember cookie is the framework's `remember_web`, whose value holds a fingerprint of the password
  hash, so a changed password ends every session and remember cookie. `middleware.VerifyFormToken` replaces the framework's
  form-token check, which sets an `XSRF-TOKEN` cookie the contract forbids. The 419 is its.
- **Throttle**: five tries per email (trimmed, lowercased) and client address in a minute that begins with the first, kept in
  the process (`identity/throttle.go`), so a second process counts apart: keep the counts in the database if the app is
  run in several. A try is counted before the password is looked at, so tries made together cannot all be looked at. The
  client address is the framework's `r.IP()`, which trusts `X-Forwarded-For` only from the proxies the app is told.
  The throttle holds at most 100000 keys; past that a new pair waits out a minute.
- **Links** (reset and invitation) hold a 256-bit token, stored as the SHA-384 of it in `mainstay_password_resets` with the
  account, one row per account. A link is at `APP_URL` and never at the host a request named. A reset link is mailed once a
  minute at most, whatever the answer; an invitation always mails a new one. A link used or expired is refused as a link
  that was never there.
- **Mail** goes over SMTP (`identity.SMTP`, the mailer `smtp`, the default unless `MAIL_MAILER` names another) to `MAIL_HOST`
  (127.0.0.1) and `MAIL_PORT` (25), with TLS where the server offers it and a sign-in where `MAIL_USERNAME` is set. A mail
  that cannot be sent is reported and answered like one that was: the answer must not tell an account from none. With
  `MAIL_MAILER=log` the framework logs each mail, a link and its token included.
- The contract suite for identity needs `APP_URL=http://127.0.0.1:8080` (the origin of `MAINSTAY_ADMIN_URL`) and `MAIL_PORT`
  set to the port of its sink; seed again, and restart the app, before each run.
