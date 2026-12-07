# Contract

What the PHP, Rust and Go apps share. Each app is native and shares no backend code; parity means
every app passes the same black-box suite over HTTP.

- `api.openapi.yaml`: the content API's routes, parameters and refusals, extracted from the PHP
  package. PHP is the reference until the suite is complete, then the suite is.
- `content-model.md`: the content model so far (read-only entries, public read, scalar
  fields, locales), with the PHP source of each rule and the PHP behaviour not copied.
- `fixtures/seed.json`: the types and entries every app serves for the suite.
- `suite/`: the black-box suite (vitest, TypeScript, no dependency beyond the repo's vitest).
- `php/`: the PHP reference app: the fixture types, the seed loader and a server.

Still to extract: the block schema, the export/import format, and the rest of the API beyond slice 1.

## Running the suite

From the repository root, with the app under test already serving the seed:

```
MAINSTAY_BASE_URL=http://127.0.0.1:8080/api/mainstay pnpm exec vitest run --config contract/suite/vitest.config.ts
```

`MAINSTAY_BASE_URL` is the API root, prefix included, with no trailing slash needed. The suite
sends only `GET` and never writes, so it can be run again against the same process. It has its own
config and is not picked up by `pnpm test`.

`MAINSTAY_IGNORE_KEYS` (comma-separated, default none) names keys the suite strips from payloads
and type descriptions before comparing. The PHP reference sets `content`.

## Running the suite against PHP

From the repository root, after `composer install` and `pnpm install`:

```
php contract/php/prepare.php
php -S 127.0.0.1:8080 contract/php/server.php
```

and, in another shell:

```
MAINSTAY_IGNORE_KEYS=content MAINSTAY_BASE_URL=http://127.0.0.1:8080/api/mainstay pnpm exec vitest run --config contract/suite/vitest.config.ts
```

The database is SQLite in `contract/php/database.sqlite`. For a server, give both PHP commands
`DATABASE_URL`, `postgres://user:password@host:port/database` or `mysql://...`.
**`prepare.php` drops every table of that database**, so point it at one of its own.

## What each app provides

- Serve the API of `content-model.md` under a prefix, with no authentication.
- Declare the types of `fixtures/seed.json` in its own code, and create their tables with its
  `mainstay:sync`.
- Before the suite runs, hold exactly the entries of `fixtures/seed.json`, loaded on boot or by a
  seed command of the app's own, which in Rust and Go loads entries only and refuses a file whose
  types are not the declared ones. The file holds `locales` (the content locales, the default
  first), `types` (handle, label, fields, a field with `localized: true` where it differs between
  locales) and `entries` by type handle, each entry with its fixed `id`, `createdAt`, `updatedAt`,
  `fields` (the shared fields) and `translations` (by locale, the localized fields). An entry is
  written in exactly the locales `translations` names. `title` is implicit, localized and in every
  translation; a field absent where it belongs is null. Ids and stamps are stored as given, not
  generated.
- The port and prefix are the app's own choice; the suite learns them only from `MAINSTAY_BASE_URL`.

## Databases

The Rust and Go apps run on PostgreSQL, MySQL and SQLite, picked by the scheme of `DATABASE_URL`,
and CI runs their tests and the suite on all three. SQL Server, which PHP supports, is a stated gap:
neither framework supports it. MariaDB is not tested.

As in PHP, each type has a table `<handle>` and a sibling `<handle>_locales`, unique on
`(parent_id, locale)`, and `title` is localized. Rust and Go do not create PHP's `site_id`,
`owner_id`, `published_by`, `template` or `deleted_at` columns. Their `mainstay:sync` creates missing
tables and columns, drops and retypes nothing, and fails on a column that differs from the declaration.
