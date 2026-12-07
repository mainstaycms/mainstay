# Mainstay for Rust

Slices 1 and 2b of Mainstay as a native app on [Laravel for Rust](https://laravel.com/rust/docs): the
read-only content API of `contract/` (types, entries, listing with sort and pagination, content locales), stored in
PostgreSQL, MySQL or SQLite. The contract is in `../../contract`; this app passes its black-box
suite.

## Declaring content types

Types are declared in code, in `src/content_types.rs`, which a real site replaces with its own:

```rust
ContentType::new("blog_post", "Blog Post").fields([
    Field::text("slug"),
    Field::integer("words").optional(),
    Field::textarea("summary").optional().localized(),
    Field::select("status", &["draft", "live"]),
]),
```

A field is required and shared by every locale unless it says `.optional()` or `.localized()`.
`title` is implicit, required and localized. An invalid declaration stops the app as it boots.

## Locales

The content locales are `en`, the default, and `nl`; `MAINSTAY_LOCALES=en,nl` changes them, the
default first (`src/config/content.rs`). `?locale=` picks the one the entry routes read, and one
that is not configured is a 422. There is no fallback: an entry is only there in the locales it is
written in.

## Storage

As in the PHP package, each type has two tables: one named by its handle (`id`, the shared fields,
`created_at`, `updated_at`) and `<handle>_locales` (`parent_id`, `locale`, the localized fields;
unique on `parent_id` + `locale`). Columns are the snake_case of the field names. Fields are not indexed; add indexes when a type grows large enough to need them.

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
laravel mainstay:sync           # or: cargo run -- mainstay:sync
laravel db:seed                 # the contract's entries
laravel serve --port 8080       # API under /api/mainstay
cargo test                      # needs DATABASE_URL; the user must be able to create databases
```

The driver is chosen by the scheme of `DATABASE_URL`:

```
postgres://postgres@127.0.0.1/mainstay
mysql://root@127.0.0.1/mainstay
sqlite://storage/app/database.sqlite?mode=rwc
```

`db:seed` replaces every entry with those of `MAINSTAY_SEED_FILE` (default
`../../contract/fixtures/seed.json`), and refuses a file whose type list is not the one declared or that writes an entry in a locale
that is not configured.
The framework answers only the `APP_URL` host outside the `local` and `testing` environments, so
set `APP_ENV=local` or a matching `APP_URL` when reaching the app by another host name.

Contract suite, from the repository root:

```
MAINSTAY_BASE_URL=http://127.0.0.1:8080/api/mainstay pnpm exec vitest run --config contract/suite/vitest.config.ts
```
