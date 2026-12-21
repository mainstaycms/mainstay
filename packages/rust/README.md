# Mainstay for Rust

Slices 1, 2b, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15 and 16 of Mainstay as a native app on [Laravel for Rust](https://laravel.com/rust/docs): the
content API of `contract/` (types, entries, listing with filtering, sort and pagination, content locales,
API tokens and permissions, creating, updating, translating and trashing entries, reading and writing globals,
relation fields read to a `depth`, taxonomies, their terms and terms fields, rich text, drafts, publishing, paths,
media, blocks, `GET /schema` and the MCP endpoint), stored in PostgreSQL, MySQL or SQLite. The contract is in `../../contract`; this app passes its black-box
suite.

## Declaring content types

Types are declared in code, in `src/content_types.rs`, which a real site replaces with its own:

```rust
ContentType::new("blog_post", "Blog Post", "blog_posts").public().fields([
    Field::text("slug"),
    Field::integer("words").optional(),
    Field::textarea("summary").optional().localized(),
    Field::select("status", &["draft", "live"]),
    Field::integer("budget").internal(),
    Field::text("code").max(8),
    Field::number("score").optional().min(-1.5).max(99.5),
    Field::select("size", &["s", "m"]).default("m"),
]),
```

A field is required and shared by every locale unless it says `.optional()` or `.localized()`.
`title` is implicit, required and localized, and so is `content`, optional localized rich text ("Rich
text"). The third argument is the noun of the type's
capabilities (`edit_blog_posts`). A type is private unless it says `.public()`; an `.internal()`
field is shown only to a caller who may edit the type.

A create holds a value to `.max(n)` on a text (characters, 1 to 255, which it is without one) and
`.min(n)`/`.max(n)` on a number, and stores `.default(value)` where the field is left out. An invalid
declaration, a default the field does not take included, stops the app as it boots.

A global, a type with one record such as a site's footer, is declared beside them, with no plural, `title`
or `content`; its capabilities are named by its handle:

```rust
ContentType::global("banner", "Banner").public().fields([
    Field::text("heading").localized(),
    Field::text("code").max(8),
]),
```

Its handle shares the entry types' namespace. `GET /types` lists it with `"shape": "global"`.

## Relations

A relation points at entries of the types named, one or a list of them, from an entry or a global:

```rust
Field::relation("author", &["person"]).optional(),
Field::relation_list("refs", &["person", "story"]).optional(),
```

A write names a target by its id, or by `{"type","id"}` where the field names several types, and a
read at `?depth=0` answers the same. Deeper (1 by default, at most 1 for nobody and 3 for a token) each
target the reader may see is embedded as its own payload. The rules are in
`../../contract/content-model.md` ("Relations"). Of this app:

- References are not limited in number, in a list or in a read; only the 1 MiB body bounds a list.
  A read at depth 3 of long lists can be very large.
- A read makes one query per target type at each level, however many references there are, and a
  write one per target type among the references it adds; each query binds at most 10000 ids.
- A reference is stored as the target's id with no foreign key. Trashing a target writes nothing
  to the entries pointing at it.

## Taxonomies

A taxonomy is a type whose entries are terms, and a terms field on an entry type or a taxonomy holds a
list of one taxonomy's terms:

```rust
ContentType::taxonomy("tag", "Tag", "tags").public().fields([Field::text("slug").optional().localized()]),
ContentType::new("guide", "Guide", "guides").public().fields([Field::terms("tags", "tag").optional()]),
```

A term is read and written over the entry routes (`/entries/tag`). Writing one, and seeing its internal
fields, takes `manage_<plural>` or `manage_terms` and nothing else; writing an entry's terms field takes
only what writing the entry does. A write names terms by id, in the order they are to be kept, and
creates none. `?where={"tags":3}` or `{"tags":{"in":[3,5]}}` lists the entries holding a term; a trashed
term matches nothing. The rules are in `../../contract/content-model.md` ("Taxonomies"). Of this app:

- Each taxonomy has a table `<handle>_entries` (`term_id`, `entry_type`, `entry_id`, `position`), which
  `mainstay:sync` creates and never changes; unique on the entry and the term, indexed on the term, with
  no foreign key.
- A list is not limited in number; only the 1 MiB body bounds it. Its rows are written 5000 to a
  statement, and a read makes one query per terms field at each level, in batches of 10000 entries.
- An update replaces the list inside its transaction, with the entry's row held, so racing updates
  keep one whole list.

## Rich text

`Field::rich_text("lede")` holds a ProseMirror document as JSON, and every entry type and taxonomy has
one, `content`. A write takes only the nodes, marks, attributes, nesting and link hrefs of the closed
schema in `../../contract/content-model.md` ("Rich text"), checked in `src/content/document.rs`;
anything else is a 422 and nothing is stored (the `content` of a type naming blocks takes `block` nodes
besides, "Blocks"). No HTML is made or answered, so whoever renders a document
escapes it ("Rendering"). Neither `where` nor `sort` takes one. Of this app:

- A document is stored as JSON in a text column (`LONGTEXT` on MySQL), not the database's JSON type:
  PostgreSQL's `jsonb` refuses the NUL a text may hold, and MySQL's refuses more than 100 levels and
  rewrites what it stores. Member order is kept; spacing and string escapes are not, and an `order` of
  `-0` is stored as `0`.
- Besides the 1 MiB body, only its depth is bounded: a document nesting more than 2048 arrays and
  objects (1021 quotes, or about 510 lists, in each other) is a 422. PHP takes 252 quotes.
- A document is read, answered and dropped by recursion, so the app's threads have a 64 MiB stack
  (`RUST_MIN_STACK`, which it sets itself).
- A document stored around the app, by a database edited by hand, is answered as stored, up to 10 000
  arrays and objects in each other; deeper, or no JSON, reads as null.

## Blocks

A site block is a part of a page with fields of its own, declared beside the types (`declare_blocks` in
`src/content_types.rs`). An entry type names the blocks its `content` holds at its top level, and a block
the blocks it holds inside it, and whether text among them:

```rust
Block::new("hero").fields([Field::text("headline").max(40)]),
Block::new("grid").blocks(&["hero"]),
Block::new("column").blocks(&["grid", "column"]).text(),

ContentType::new("landing", "Landing", "landings").blocks(&["hero", "grid", "column"]),
```

A block takes any field a type does but terms, none of them localized, internal or named `id`; an invalid
declaration stops the app as it boots. Globals and taxonomies name no blocks. A write is checked block by
block, anything wrong in it is a 422 keyed by `content` and writes nothing, and a read answers each block's
data as an entry's fields. The rules are in `../../contract/content-model.md` ("Blocks"). Of this app:

- Blocks are not limited in number or depth: the 1 MiB body and the 2048 arrays and objects of a document
  ("Rich text") are what bound them, which is 1022 columns in each other.
- A read makes the queries it would without blocks: one per target type at each level and one for media,
  however many blocks there are. It shows a target in every block that names it, so many blocks naming one
  large entry make a large answer.
- A content stored around the app is read with what no write stores left out, and never fails a read. A
  block with no id or a repeated one is answered a new one each read, and a write that leaves such a repeated
  id in place is a 422.
- Every image is also copied at the sizes blocks' image fields declare: after declaring one, run
  `mainstay:sync`.

## Media

The library holds images and documents. A type points at them with image and file fields:

```rust
Field::image("cover", &[("square", &[120, 120]), ("wide", &[300])]).optional(),
Field::file("paper", &["pdf"]).optional(), // `&[]` takes every extension
```

`[width]` scales to a width; `[width, height]` cuts to that shape around the focal point first. A read
answers an image with each size and its half and quarter in AVIF and WebP, and a file with where it
downloads. Nothing uploads yet: `db:seed` is what stores items. The rules are in
`../../contract/content-model.md` ("Media"). Of this app:

- **Set `APP_KEY`** (`laravel key:generate`). It signs the addresses of restricted files. Without one of
  32 random bytes, as `key:generate` makes it (`APP_PREVIOUS_KEYS` likewise), every request but the health
  check is a `500`, with the reason in the log, and nothing is read or written. Commands run.
- Files are under `storage/app/media`: `originals/` (never served, they carry EXIF and GPS), `documents/`
  and `copies/`. Back it up with the database; several servers need it shared.
- `GET /media/{file}` and `GET /media/s/{file}` (signed, for an hour) serve copies and documents. A name
  is only compared with the names the item has, so none reaches another file. No entry gets the path
  `/media`, or one under it, in the default locale.
- Copies are written when an image is stored, never on a request. After declaring another size, run
  `mainstay:sync`, which writes the copies the images lack; until then their addresses are a `404`.
  Files of sizes no longer declared and of items deleted by a reseed stay on disk.
- A debug build takes about half a minute to encode the fixtures' copies the first time.
- A copy keeps no metadata of its original, a colour profile included, so a wide-gamut original looks
  duller in its copies.

## Access

A caller without a token reads the public types. `Authorization: Bearer <secret>` reads every type,
and a type's internal fields where both the token and its account hold `edit_<plural>` or
`edit_entries` and neither is denied; a Bearer secret that is not stored is a 401 everywhere. The
rules are in `src/access/` and `../../contract/content-model.md` ("Access").

```
laravel mainstay:token you@example.com "CI build" --capability=edit_blog_posts
```

The secret is printed once, as the only line of standard output; only its SHA-384 is stored. A token
does not expire: delete its row in `mainstay_tokens` to revoke it. Roles and accounts live in
`mainstay_roles` and `mainstay_users`; this slice has no command that creates them.

## Filtering

`GET /entries/{type}?where={"status":"live","views":{">":10}}` lists the entries that meet every
condition; the operators and what each value means are in `../../contract/content-model.md`
("Where"). A key is `id`, `createdAt`, `updatedAt` or a field the caller may see, rich text
aside, and a value has that key's JSON type. Anything else is a 422, as are a member named twice in one object,
`where[..]` and `where` given twice. The limits:

- `where` is at most 16384 bytes once URL-decoded and trimmed, and holds at most 100 conditions (one
  operator on one key) and 1000 values (single values and list elements, nulls included).
- A whole number on an integer field or `id` is within the signed 64-bit range, however it is written.
- A string compared with a text holds no NUL, unless it is blank.
- A relation is a key only where it holds one entry of one type, with `=`, `!=`, `in` and `not_in`
  on the target's id. No relation is a sort key.
- A terms field is a key with `=` and `in` on term ids ("Taxonomies"), and no sort key.
- Dates are `YYYY-MM-DD` or an RFC 3339 date-time with upper-case `T` and `Z`, without leap seconds,
  from the year 1000 on.

## Creating

`POST /entries/{type}` with `{"data":{...},"locale":"nl"}` writes an entry in that locale, live at
once, and answers it with a `201`. The token and its account must hold both `edit` and `publish` of
the type. Who may is decided before the body is read; the entry and its translation are written in
one transaction. The rules are in `../../contract/content-model.md` ("Create"). Of this app:

- A body is at most 1 MiB (`413` past it) and sent as `application/json`. A member named twice in the
  body or in `data` is a 422.
- A moment is stored up to `9999-12-30T22:00:00Z`, where the framework's timestamps end; a later one
  is a 422.
- A textarea has no limit of its own beyond the body's.
- Form method spoofing (`_method`, `X-HTTP-Method-Override`) is off.

## Updating and trashing

`PATCH /entries/{type}/{id}` with `{"data":{...},"locale":"nl"}` writes only the fields given, live at
once, and answers the entry. A locale the entry is not written in is added as a translation, its
localized fields left out taking their defaults. `DELETE /entries/{type}/{id}` trashes the entry in every
locale and answers `204`. The rules are in `../../contract/content-model.md` ("Update", "Delete"). Of this app:

- Who may is decided from the token and the entry's owner before the body is read: an update needs
  `edit`, `edit_published` and `publish` of the type, a delete `delete`, each also as `edit_others` or
  `delete_others` where the entry was made by another account. An entry stores its owner (`owner_id`,
  the account that created it; none for a seeded one) and, once trashed, `deleted_at`. A trashed row stays,
  so its id is never given to another entry.
- An update with no `locale` of an entry not written in the default locale is a 404 before the caller is
  judged, as the contract orders: for such an entry the body is read ahead of that, for its `locale` alone,
  and one that cannot be read names none.
- An id past 64 bits is a 404. A body is at most 1 MiB (`413`) on a PATCH; a delete reads none.
- Racing writes to one entry take turns on its row, so each of several updates of different fields
  is kept, a translation added at once is written once, and an update never revives a trashed entry.
  Writes are run again after a deadlock or a busy SQLite, twelve times in all.

## Globals

`GET /globals/{type}` reads a global in one locale, and `PUT /globals/{type}` with
`{"data":{...},"locale":"nl"}` writes it, live at once. A global holds nothing until it is written, so a
read of one not written in the locale is a 404, and the first write names its locale. A `PUT` is a merge:
it writes only the fields given, and a locale or the global itself written for the first time takes what
it leaves out as a create would. The token and its account must hold both `edit` and `publish` of the
global: `edit_<handle>`, `publish_<handle>`, or `edit_globals`, `publish_globals`; nothing else
counts. The rules are in `../../contract/content-model.md` ("Globals"). Of this app:

- Who may write is decided before the body is read, then the body's size (`413` past 1 MiB), then a
  write with no locale needing the global written in the default one (`404`).
- A global's main table has a `site_id`, always 1 and unique, which holds it to one record, and no
  `owner_id` or `deleted_at`. `db:seed` empties a global; the seed holds none.
- A write takes turns with others on the record as an update does. The first write inserts the row
  only where none exists, so racing first writes make one record with one id; a first write that lost
  the race writes only the fields it gave, never its defaults over the winner's values. On MySQL such
  a race can deadlock, so a global's write is run again, twelve attempts in all.
- `POST`, `PATCH` and `DELETE /globals/{type}` are a `405`; `/entries/{global}` and `/globals/{entry type}`
  are a `404`.

## Drafts

`POST /drafts` with `{"type":"sample","entry":7,"data":{...},"locale":"nl"}` saves changes that are not live
yet, `GET /drafts/{id}` and `GET /drafts?type=&entry=` read them, `POST /drafts/{id}/publish` writes them
live and `DELETE /drafts/{id}` discards them. Saving, reading and discarding take `edit` (a live entry's,
`edit_published` too), publishing takes `publish`, and another account's entry or draft `edit_others`
besides. No other route reads a draft. The rules are in `../../contract/content-model.md` ("Drafts"). Of
this app:

- A draft is one row of `mainstay_drafts`, which `laravel migrate` creates (run it after an upgrade; the
  draft routes fail without it). Its values are one JSON text column, so they are kept to the digit, NUL
  and depth that an update keeps. Unique on the type and entry: one draft for a live entry, one for a
  global (entry 0), any number for entries not published yet.
- A save, a publish and a discard of one draft take turns on its row; a publish then holds the entry's or
  global's row, as any write does, and writes every locale and deletes the draft in one transaction.
- A required field a draft holds empty is refused at publish; a required boolean publishes as `false`.
- A save's body past 1 MiB is a `413` before anything but the token is judged, since the body names the
  type.
- A draft is not limited in size or number; only each save's body is bounded.

## Paths

A type that declares a route gives each entry a path in every locale it is written in, its `uri`, and
`GET /path?uri=&locale=` finds it there:

```rust
ContentType::new("brief", "Brief", "briefs").route("/news/about"),
ContentType::new("page", "Page", "pages")
    .route_per_locale(&[("en", "/{section}/{slug}"), ("nl", "/{section}/pagina/{slug}")])
    .fields([Field::text("section"), Field::text("slug").localized()]),
```

The default locale is served at the root and every other under `/{locale}`; a `uri` never holds the prefix. The
rules are in `../../contract/content-model.md` ("Paths"). Of this app:

- Paths are the module `src/content/paths/`; a row of `mainstay_paths`, unique on locale and path, is what
  holds one, so the database decides which of two writes racing for a path takes it. `laravel migrate` creates
  the table: run it after an upgrade, before `mainstay:sync`.
- Every path under the API's prefix and `/up` are the app's own, so no entry gets one in the default locale.
- A route naming a field a path can't be built from, or lacking a pattern for a configured locale (the fixtures'
  `page` has `en` and `nl` only), stops the app as it boots.
- **Entries from before their type had a route:** `mainstay:sync` gives each the paths it can, and warns of each
  it can't (a value that is no lowercase slug, or a path taken, too long or answered by something else). Such an
  entry reads `uri` `null` in that locale. A later write is refused (422 keyed by the fields the patterns name)
  only where it adds a locale or names a field that locale's path is built from; otherwise it succeeds and
  leaves the path unbuilt.
- `mainstay:sync` removes the paths of types that no longer declare a route. It does not rebuild paths after a
  pattern changes: an entry keeps its own until it is next written.
- `db:seed` removes every path and builds none (the contract's seed has no routed entry); `mainstay:sync`
  afterwards builds them for a seed file of your own that has some.

## Locales

The content locales are `en`, the default, and `nl`; `MAINSTAY_LOCALES=en,nl` changes them, the
default first (`src/config/content.rs`). `?locale=` picks the one the entry routes read, and one
that is not configured is a 422. There is no fallback: an entry is only there in the locales it is
written in.

## Storage

As in the PHP package, each type has two tables: one named by its handle (`id`, the shared fields,
`created_at`, `updated_at`) and `<handle>_locales` (`parent_id`, `locale`, the localized fields;
unique on `parent_id` + `locale`). Columns are the snake_case of the field names. Fields are not indexed; add indexes when a type grows large enough to need them.
A terms field is no column but rows of its taxonomy's `<handle>_entries` table ("Taxonomies").
A relation to one entry of one type is a nullable-as-declared integer column; a list, or a relation to
several types, is JSON in a text column (null for an empty list). `mainstay:sync` can't tell those two
JSON shapes apart, so changing a field between them, or taking a type out of `to`, needs its stored
values rewritten by hand.

`mainstay:sync` also gives a table made before slice 6 its nullable `owner_id` and `deleted_at`.

`db:seed` writes the seed's own ids and moves PostgreSQL's sequences past them. Rows imported with
their ids by other means need the same, or a later create collides with one.

`mainstay:sync` creates the tables and columns that are missing. It never drops or retypes
anything: where an existing column doesn't match its declaration (type or nullability, a field that
moved between the two tables, a required field that rows already there have no value for) it names
every mismatch, changes nothing and exits non-zero. A column that is no longer declared is left
alone; a required one still refuses rows that don't fill it. Renaming a field adds a new column.
On PostgreSQL and SQLite the changes are made in one transaction, so a sync that fails part way
changes nothing and can be run again. MySQL commits each schema statement at once, so there it keeps
what it already did, and a half-made table may then need repair by hand.

## Identity

Admin accounts sign in at `/admin/login` with a plain server-rendered form. The signed-in pages are drawn in the admin frame (slice 18, `../../contract/admin-frame.md`): the navigation each account is offered, the command centre, the user menu, the dashboard shell, the settings screen, the account page and the not-found. The shared build (`../cms/dist`) is compiled into the binary (`src/admin/assets.rs`, `include_bytes!`), so the app builds from the repository layout and a change to `dist` needs a rebuild; it is served at `/vendor/mainstay/<file>` with `Cache-Control: no-cache`. The account page's current-password check is throttled like a sign-in, per account and address; a new password or email ends the other sessions or the mailed link. The rules are in `../../contract/identity.md`. Of this app:

- Passwords are Argon2id at the contract's costs (`m=47104,t=1,p=1`, 16-byte salt, 32-byte tag, PHC string) from
  the `argon2` crate. A stored hash is checked at the costs it names, within bounds; one of other costs is
  written again at the contract's after a good sign-in. At most 4 hashes run at once (each fills 46 MiB).
- Reset and invitation tokens are stored as SHA-384 hex in `mainstay_password_reset_tokens`, valid 60 minutes
  and spent once, in the transaction that stores the new password. Links are built from `APP_URL`.
- Sign-in is throttled to 5 tries a minute per email and address (`request.ip()`; proxy headers count only
  where trusted proxies are configured). The counter is in the cache: use a shared `CACHE_STORE` when more than
  one server runs.
- Sessions are in the database (`SESSION_DRIVER` defaults to `database`, cookie `mainstay_session`). The
  `XSRF-TOKEN` cookie is removed; forms carry `_token`.
- Mail goes through a hand-written plain SMTP transport (`MAIL_HOST`, `MAIL_PORT`; no STARTTLS, no AUTH).
  Production needs STARTTLS and AUTH added before mail leaves a trusted network.
- `laravel mainstay:user <email> --role=<role> [--name=<name>]` makes the first account, asking for the
  password twice. `db:seed` also loads `MAINSTAY_IDENTITY_FILE` (default `../../contract/fixtures/identity.json`,
  public passwords: never seed a real site).

## Running

```
cp .env.example .env            # DATABASE_URL, APP_ENV=local
laravel key:generate            # APP_KEY, which signs restricted media addresses
laravel migrate                 # roles, accounts, tokens, drafts, paths and the media library
laravel mainstay:sync           # content tables and image copies; or: cargo run -- mainstay:sync
laravel db:seed                 # the contract's fixtures, for development only
laravel serve --port 8080       # API under /api/mainstay
cargo test                      # needs DATABASE_URL; the user must be able to create databases
```

`cargo test` also builds `<database>_committed` beside the one `DATABASE_URL` names (for SQLite a
file under `target/`) and leaves it there, for the writes that have to be committed to be tested.

The driver is chosen by the scheme of `DATABASE_URL`:

```
postgres://postgres@127.0.0.1/mainstay
mysql://root@127.0.0.1/mainstay
sqlite://storage/app/database.sqlite?mode=rwc
```

On SQLite, add `&journal_mode=wal&synchronous=normal` where entries are written, and `&busy_timeout=<ms>`
to wait longer than the default 5 seconds. Writes take SQLite's one write lock with their first
statement and wait for it up to the busy timeout, and are run again after that; with the defaults reads
block writes, and a write that still waits past the timeout under very many writers is a `500` that wrote
nothing.

`db:seed` removes every draft and path and replaces every media item, entry, role, account and token with those of `MAINSTAY_SEED_FILE` (default
`../../contract/fixtures/seed.json`). That file's token secrets are public, so never seed a real
site with it. The seeder stores the content of a type naming blocks as given, unchecked. It refuses a file whose type or block
list is not the one declared or that writes an entry in a locale
that is not configured.
The framework answers only the `APP_URL` host outside the `local` and `testing` environments, so
set `APP_ENV=local` or a matching `APP_URL` when reaching the app by another host name.

Contract suite, from the repository root, against a server with an `APP_KEY`. It writes entries, so seed before each run
(`MAINSTAY_TOKEN_COMMAND` runs `mainstay:token` against
the same database; without it those tests are skipped):

```
MAINSTAY_BASE_URL=http://127.0.0.1:8080/api/mainstay \
DATABASE_URL=... MAINSTAY_TOKEN_COMMAND='env -C packages/rust target/debug/mainstay mainstay:token' \
pnpm exec vitest run --config contract/suite/vitest.config.ts
```

## Schema

`GET /schema` answers the JSON Schema 2020-12 of every payload the caller may be handed: one definition per type it may read, plus `Document`, `Node`, `Image`, `ImageCopy` and `File`. It is made from the same field declarations as `/types` (`Field::payload_schema` beside `Field::input_schema`), so nothing is written by hand. The rules are in `../../contract/content-model.md` ("Schema"). Of this app:

- A document depends only on which types the caller reads and which of them it sees the internal fields of, so one is built for each such class and kept in memory for the life of the process (`content/schema.rs`); the answer is `Cache-Control: private, no-store`.
- A reference to several types names them only to a caller who reads every one; to nobody, where one is private, its `type` is any string, in `/schema` and in a type's `input`.
- A rich text takes null whether or not it is required. A document's nodes are described by their `type` alone, and a block's data not at all. An image's `sizes` take any name.

## MCP

`POST /api/mainstay/mcp` serves the content API to an MCP client as fourteen tools over JSON-RPC: stateless Streamable HTTP, one message a POST, answered with one `application/json` object (202 for a notification), never SSE and never a session id. The rules are in `../../contract/content-model.md` ("MCP"). Of this app:

- It is built on the official SDK, [`rmcp`](https://crates.io/crates/rmcp) 3.16 (Apache-2.0), with only the `server` and `transport-streamable-http-server` features: the SDK's `StreamableHttpService` answers `initialize`, `ping`, `tools/list`, `tools/call` and `server/discover`, and the protocol checks of 2026-07-28 (`-32020`, `-32022`). It serves `2025-06-18`, `2025-11-25` and `2026-07-28`; `initialize` always answers a version of the first two. Which versions are served is `Server::supported_protocol_versions` and `SERVED_VERSIONS` in `src/mcp/`.
- What the contract fixes and the SDK does not is `src/mcp/`'s own: `endpoint.rs` judges the caller first (a token that is not stored is a 401 before the body is read, as on every route), then the body's size (413 past 1 MiB), then `envelope.rs` reads the message (`-32700`, `-32600`, a batch, `id: null`, `-32602` for params, a tool that is none or arguments that are no object; a notification is answered 202 there and never reaches the SDK), then a protocol version in the header that is not served. A tool call is handed to the SDK without its arguments, which travel beside it as the JSON text they were sent as. The SDK's own checks of `Host` and `Origin`, which guard servers on a loopback address, are off: the API is served on whatever host it is.
- A tool is a route, not a second write path: every tool calls the function the REST handler calls (`src/operations/`), for the same `Caller`, so authentication, capabilities, internal fields, private types, drafts and restricted media are decided in one place. A write is given to the operation as the JSON body a client would have sent (`data` and `locale` as sent, byte for byte), so strings are stripped exactly as REST strips them. The arguments of each tool are checked against its JSON types in `tools.rs` and refused by name (`id: must be an integer.`); a refusal is a 200 result with `isError`, a REST 422's `errors` one `key: message` line each.
- The tool listing is one list for every caller; a `type` argument's `enum` is the handles `GET /types` lists that caller, of the tool's shape.
- Bounded: a body is read up to 1 MiB (the rest of a larger one is drained to 16 MiB and thrown away, as for a write); at most 64 bodies are read at once and the next waits for a place, never a 429; a body nested past 1000 levels is 400 with `-32600`, and `params` nested past rmcp's 128 are `-32700`. Where the SDK or an operation fails in a way no route would refuse with, the tool answers `The server could not do that.` as an error result and the fault is reported, so no client input gives a 5xx or `-32603`.
- The SDK runs a request's handler on a task of its own, so a tool call re-enters the request's context (`Context::scope`) and runs on `laravel::task::spawn`, which turns a panic into a failed call.
