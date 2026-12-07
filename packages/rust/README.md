# Mainstay for Rust

Slice 1 of Mainstay as a native app on [Laravel for Rust](https://laravel.com/rust/docs): the
read-only content API of `contract/` (types, entries, listing with sort and pagination), stored in
Postgres. The contract is in `../../contract`; this app passes its black-box suite.

## Storage design

Two tables, whatever types are declared:

- `entry_types`: one row per declared type (`handle` primary key, `label`, `position` for
  declaration order, `fields` as jsonb holding the declared field list).
- `entries`: one row per entry (`entry_type`, `entry_id`, `fields` jsonb, `created_at`,
  `updated_at`; unique on `entry_type` + `entry_id`).

Why a jsonb `fields` column and not a table or columns per type: a type is data here, so declaring
one must not need a migration, and the contract's scalar fields are all JSON scalars. Ids are
unique per type, not across types, which the composite unique key models directly (the table's own
`id` is only a surrogate). Sorting casts the stored value to the SQL type of the field
(`bigint`, `double precision`, `boolean`, or text under the database's own collation),
with absent values forced last by a leading `is null` key. The cost is that sorts on a field are
not indexed; add an expression index per sortable field when a type grows large enough to need it.
Later slices that need relations or media will add tables of their own beside these.

## Running

```
cp .env.example .env            # DATABASE_URL, APP_ENV=local
laravel migrate:fresh --seed    # or: cargo run -- migrate:fresh --seed
laravel serve --port 8080       # API under /api/mainstay
cargo test                      # needs DATABASE_URL pointing at a Postgres server
```

`db:seed` replaces every type and entry with `MAINSTAY_SEED_FILE` (default
`../../contract/fixtures/seed.json`). The framework answers only the `APP_URL` host outside the
`local` and `testing` environments, so set `APP_ENV=local` or a matching `APP_URL` when reaching
the app by another host name.

Contract suite, from the repository root:

```
MAINSTAY_BASE_URL=http://127.0.0.1:8080/api/mainstay pnpm exec vitest run --config contract/suite/vitest.config.ts
```
