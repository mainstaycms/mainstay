# Laravel for Go Application

This is Mainstay's Go app: a headless content API on Laravel for Go. Its admin is the shared TS bundle, not part of this app.

## Project Layout

- `bootstrap/app.go` — Application options (`bootstrap.Options()`): API routes and prefix, database drivers, commands, services.
- `content/` — The content model (type declaration, validation, listing, filtering, sort, creation, updates, payloads); no I/O. A create, an update and a global's write read their body and values through the same `readRequest` and `Field.created`.
- Rich text: `content/richtext.go` is the closed schema, the only check between a body and a stored document. The bytes checked are the bytes stored, as text: never re-encode a document or move it to a database JSON column.
- Blocks: `content/blocks.go` declares them, `content/blocktree.go` reads a document in one pass (never read a level's children from their bytes again, which is quadratic), and `content/blockcontent.go` is the one reading of a content that names blocks, for a write, a draft's save and a stored read. What may point at a target or item is walked with `Field.Pointers`, never `entry.Values` alone, or blocks are missed. The encoder stops at 10000 levels: every answer goes through `handlers.JSON`, which splices documents in, and `maxBlockDepth` bounds what is encoded level by level.
- `site/` — This site's content types and blocks, as Go structs: entry types with `content.MustDeclare`, taxonomies with `content.MustDeclareTaxonomy`, globals (one record each, such as a footer) with `content.MustDeclareGlobal`, in one list and one handle namespace. A real site replaces them.
- `access/` — Who may read, create, update and delete what (by an entry's owner), who may write a global or a term, how deep a caller may read, and what a token may hold; the only place that decides it, no I/O.
- `actions/` — Content and token reads and writes, and the schema sync. Every read of entries skips the trashed; a write takes the entry's row first and writes only the columns it names. A global's write (`globals.go`) takes its one record's row first in the same way.
- Relations: `content/relation.go` is their pure half (reading references, columns, payloads), `actions/relations.go` follows them to a depth and checks a write's targets. A payload is built through `handlers.Payloads`, so every answer applies the same reader's view; nothing queries per reference or per entry.
- Taxonomies: a term is an entry of a `Taxonomy` type, so it takes the entry routes and actions; only `access` treats it apart (`manage`). A terms field (`content.Terms`) is a list relation: ask `Field.HoldsRefs`, `Targets` and `IsList`, never the type, so both stay one path. Its only own query is `where` (`whereHoldsTerm`), written per database.
- Drafts: `content/draft.go` and `content/preview.go` are their pure half (reading a save, merging it, what a publish writes), `actions/drafts.go` and `actions/publish.go` store and publish them. A draft is never joined by a content query. Take the draft's row before any other row or plain read; publish writes through the same `writeEntry` and `writeGlobalRecord` as an update. A value a draft holds must not appear in an answer or an error to who may not read the draft.
- Media: `content/media.go` is the pure half (sizes, copy names and measures, what a field takes, payloads), `media/` reads bytes and makes copies (no database, no disk), `actions/media.go` stores and finds them, `handlers/media/` serves them. Originals keep EXIF and GPS: no route, disk mount or name may reach them. A file's path is built from the stored item and a declared size, never from the request. Restricted items are filtered in the query (`mediaByID`) and the route. Copies are written by `mainstay:seed` and `mainstay:sync`, not by requests. Tests fake the `media` disk (`tests.New` does).
- Paths: `content/route.go` is their pure half (a type's route, the path it builds, and the `inPath` check every value goes through), `paths/` is what else answers a path, the `mainstay_paths` table and the lookup, and `actions/paths.go` says which locales a write owes a path. It is a plain module with no seam for another way of giving paths. The unique index on `(locale, path)` decides races, never a look beforehand. A write settles paths with the entry's row held. A new GET route outside `/api/mainstay`, `/storage`, `/media` and `/up` must be added to `paths.Addresses` in `services.New`.
- Schema: `content/schema.go` builds `GET /schema` from the declared fields, with `Field.inputSchema` (`content/describe.go`) shared with `/types` input; never write the JSON by hand. Both take the types the caller may read (`access.Caller.Views`) and name no other: a relation to several types names its targets only to who may read them all, else `{"type":"string"}`. `Schemas` keeps one encoded document per class of caller (readable types, internals seen), so nothing a caller may not see is cached for another. A new field type or payload key needs its payload fragment in `payloadSchema`.
- MCP: `handlers/mcp/` serves `POST /mcp` on the official Go SDK, stateless with JSON answers. `envelope.go` is the pure check of a body before the SDK sees it (-32700, -32600, batches, depth, `id`); `tools.go` is the table of the fourteen tools, each a `route` that builds the `call` its REST route would have been sent and `call.run` calls that route's handler: a tool is never a second write path, so a new tool is a new route first, and authorisation, strips and refusals are not re-implemented there. `session.go` builds a server for each request (its `tools/list` is the caller's), `result.go` turns the handler's answer into a tool result. Add a tool to `tools` only with its REST route; a fault (5xx) of a route is answered by the framework, never as a refusal, and no client input may reach one.
- `routes/` — API route definitions (`api.go`).
- `handlers/` — Request handler packages organized by resource.
- `services/` — Application services built in `services.New` and accessed via `services.From(ctx)`.
- `commands/` — Console commands (`mainstay:sync`, `mainstay:seed`, `mainstay:token`).
- Content and access tables come from `mainstay:sync`, not from migrations.
- `tests/feature/` — Feature and direct component tests using `tests.New(t)`. What a test transaction would hide (concurrent writes, a rollback) is in `create_committed_test.go`, `update_committed_test.go`, `globals_committed_test.go`, `drafts_committed_test.go` and `paths_committed_test.go`, which commit; the globals and drafts ones send requests side by side.
- A route that writes decides who may write, the entry's owner included, before it reads anything; a delete reads no body. A route that writes reads its own body (`middleware.LeaveBodyUnread`, `handlers.JSONBody`) after it has authorized the caller, not through `r.Bind` or `r.Validate`.
- A global has no title, no plural (its capabilities are `edit_<handle>` and `publish_<handle>`, and `edit_globals`, `publish_globals` for all of them), no owner and no trash. Its main table holds one row, kept one by a unique `site_id` that every write names; its write is a merge that creates the record, adds the locale and writes only the fields given in one transaction.

## Commands

- Run tests: `go test ./...` (filter by name, e.g. `go test ./tests/feature -run Posts`)
- Run app commands: `laravel <command>` (e.g. `laravel route:list`, `laravel list`, `laravel migrate`), or `go run . <command>` if the `laravel` CLI is not installed
- Vet Go: `go vet ./...`
- Format Go: `gofmt -w .`

## Conventions

- Check the installed framework docs first. Never guess Laravel for Go APIs from Laravel PHP or other Go frameworks—use the `writing-laravel-go-apps` skill to locate and read the exact Markdown docs for the installed `go.laravel.com` version.
- Check sibling files before adding new code and match the application's existing patterns. Be disciplined about creating new folders—organize cleanly by domain, keep a model's authorization policy alongside the model (or in `policies/` if the project uses one), and group small sets of events or listeners together rather than splitting every type into its own file.
- Keep handlers lean and resource-oriented, using standard CRUD actions (`Index`, `Show`, `Create`, `Store`, `Edit`, `Update`, `Destroy`). When an operation doesn't fit those verbs, create a focused sub-resource handler package rather than adding custom verb functions to an existing resource.
- Write expressive, direct, idiomatic Go. Favor clear domain names, short cohesive functions, and shallow structure over layers of indirection (no speculative repositories or abstract wrappers). Use comments sparingly—only for a non-obvious *why*, never to narrate what the code does.
- Keep tests straightforward and focused on app behavior. Write HTTP feature tests (`client.Get`, `client.Post`, etc.) with subsystem fakes (`queuetest.New`, `mailtest.New`, etc.), and test jobs, listeners, and scheduled logic directly in their own test files. Verify changes with real tests rather than throwaway scripts, and do not test framework behavior itself.

## Skills

Load the relevant skill under `.agents/skills/` when working on these areas:

- `writing-laravel-go-apps` — Locating version-matched framework docs, application structure, resource handlers, action functions, and Go style.
- `database-and-models` — Models, queries, relationships, forward-only migrations, schema builder, and factories.
- `validation-and-input` — Typed request bodies (`r.Validate`), query structs (`r.Query`), `validation.For` rules, and custom rules.
- `auth-and-authorization` — Session/request authentication, `models.CurrentUser`, `auth.Ability` policies, and permission checks.
- `queues-and-workflows` — Queued jobs, durable workflows, events, listeners, and scheduled tasks.
- `testing-laravel-go-apps` — Writing feature tests, database/factory/seeder setup, faking subsystems, and testing jobs and scheduled code directly.
- `upgrading-laravel-go` — Upgrading `go.laravel.com` to the latest release and applying applicable changes from the bundled `docs/upgrade.md`.
