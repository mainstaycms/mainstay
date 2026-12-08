# Mainstay for Rust

Slices 1, 2b, 3, 4 and 5 of Mainstay as a native app on [Laravel for Rust](https://laravel.com/rust/docs): the
content API of `contract/` (types, entries, listing with filtering, sort and pagination, content locales,
API tokens and permissions, creating entries), stored in
PostgreSQL, MySQL or SQLite. The contract is in `../../contract`; this app passes its black-box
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
`title` is implicit, required and localized. The third argument is the noun of the type's
capabilities (`edit_blog_posts`). A type is private unless it says `.public()`; an `.internal()`
field is shown only to a caller who may edit the type.

A create holds a value to `.max(n)` on a text (characters, 1 to 255, which it is without one) and
`.min(n)`/`.max(n)` on a number, and stores `.default(value)` where the field is left out. An invalid
declaration, a default the field does not take included, stops the app as it boots.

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
("Where"). A key is `id`, `createdAt`, `updatedAt` or a field the caller may see, and a value has
that key's JSON type. Anything else is a 422, as are a member named twice in one object,
`where[..]` and `where` given twice. The limits:

- `where` is at most 16384 bytes once URL-decoded and trimmed, and holds at most 100 conditions (one
  operator on one key) and 1000 values (single values and list elements, nulls included).
- A whole number on an integer field or `id` is within the signed 64-bit range, however it is written.
- A string compared with a text holds no NUL, unless it is blank.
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

## Locales

The content locales are `en`, the default, and `nl`; `MAINSTAY_LOCALES=en,nl` changes them, the
default first (`src/config/content.rs`). `?locale=` picks the one the entry routes read, and one
that is not configured is a 422. There is no fallback: an entry is only there in the locales it is
written in.

## Storage

As in the PHP package, each type has two tables: one named by its handle (`id`, the shared fields,
`created_at`, `updated_at`) and `<handle>_locales` (`parent_id`, `locale`, the localized fields;
unique on `parent_id` + `locale`). Columns are the snake_case of the field names. Fields are not indexed; add indexes when a type grows large enough to need them.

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

## Running

```
cp .env.example .env            # DATABASE_URL, APP_ENV=local
laravel migrate                 # roles, accounts and tokens
laravel mainstay:sync           # content tables; or: cargo run -- mainstay:sync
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

On SQLite, add `&journal_mode=wal&synchronous=normal` where entries are written. With the defaults
reads block writes, and a create that waits past the busy timeout (5 seconds) under many writes at
once is a `500` that wrote nothing.

`db:seed` replaces every entry, role, account and token with those of `MAINSTAY_SEED_FILE` (default
`../../contract/fixtures/seed.json`). That file's token secrets are public, so never seed a real
site with it. The seeder refuses a file whose type list is not the one declared or that writes an entry in a locale
that is not configured.
The framework answers only the `APP_URL` host outside the `local` and `testing` environments, so
set `APP_ENV=local` or a matching `APP_URL` when reaching the app by another host name.

Contract suite, from the repository root. It writes entries, so seed before each run
(`MAINSTAY_TOKEN_COMMAND` runs `mainstay:token` against
the same database; without it those tests are skipped):

```
MAINSTAY_BASE_URL=http://127.0.0.1:8080/api/mainstay \
DATABASE_URL=... MAINSTAY_TOKEN_COMMAND='env -C packages/rust target/debug/mainstay mainstay:token' \
pnpm exec vitest run --config contract/suite/vitest.config.ts
```
