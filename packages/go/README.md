# Mainstay, Go

Slice 1 of Mainstay as a native app on [Laravel for Go](https://laravel.com/go/docs): the content
API of `contract/api.openapi.yaml` (read-only entries, public read, scalar fields), mounted at
`/api/mainstay`. It passes the black-box suite in `contract/suite`.

## Run it

```
DATABASE_URL=postgres://postgres@127.0.0.1/mainstay SERVER_PORT=8080 APP_URL=http://127.0.0.1:8080 \
  go run . migrate --force
go run . mainstay:seed ../../contract/fixtures/seed.json
go run .
```

Tests (`go test ./...`) need a Postgres that `DATABASE_URL` names; the framework makes its own
`_test_N` databases beside it.

The contract suite, from the repository root:

```
MAINSTAY_BASE_URL=http://127.0.0.1:8080/api/mainstay pnpm exec vitest run --config contract/suite/vitest.config.ts
```

## How content is stored

Types are declared in the contract's type format (`handle`, `label`, `fields`), validated by
`content.Type.Validate`, and kept in the `types` table. All entries of every type are kept in one
`entries` table:

| column | holds |
| --- | --- |
| `id` | the table's own key |
| `type_handle`, `number` | the type and the id the API serves, unique together (ids are unique per type) |
| `fields` | a `jsonb` object of the entry's scalar fields, as the JSON they were given in |
| `created_at`, `updated_at` | the stamps |

Why one table with a `jsonb` document: a new type needs no migration, so types stay data and later
slices can add them at runtime; every slice-1 field is a JSON scalar, so one column holds any of them;
and the values keep their exact JSON form (an integer stays `20`, a decimal `1.5`).

What it costs: no database-level type or null constraints on field values, so `content.Type.ValidateValues`
guards every write (the seed loader today). Sorting casts the field in SQL (`(fields ->> 'views')::numeric`,
`::boolean`, text under the database's own collation, `nulls last`) with the field name bound, never
interpolated, after the name has been checked against the declared fields. That is an unindexed
sort; add an expression index per hot sort key when a type grows past what a scan serves. Fields that
are not scalar (relations, blocks) will need rows of their own, as the contract says.
