# Laravel for Rust Application

This is the Mainstay content API as a Laravel for Rust application. It has no frontend; the admin is the shared TS bundle.

## Project Layout

- `src/app.rs` — Application configuration (`Application::configure()`), migrations, routing, and middleware.
- `src/content_types.rs` — The content types and blocks a site declares; a real site replaces this file.
- `src/console/` — Console commands (`mainstay:sync`, `mainstay:token`).
- `src/identity/` — Admin accounts: Argon2id passwords (`phc.rs`, `password.rs`), sign-in throttle, reset and invitation links, the plain SMTP transport. Admin pages are server-rendered views in `resources/views/admin/`, routed in `src/routes/admin.rs` under `/admin` in the web group; handlers are in `src/http/handlers/`. The account page (`handlers/account.rs`, rules in `identity/account_change.rs`) judges the form as PHP does: the confirmation first, then the current password (counted per account id and address in `identity/throttle.rs`, `account_key`), then the rest; a change is one write, and a new password logs this browser in again so every other session's fingerprint ends. The admin's not-found (`handlers/not_found.rs`) is also what a screen the account may not open answers.
- `src/admin/` — The frame every signed-in admin page is drawn in: `navigation.rs` (what the navigation and the command centre offer one account, pure), `frame.rs` (the account, navigation, title and breadcrumb a view is given) and `assets.rs` (`packages/cms/dist` compiled in with `include_bytes!`, served at `/vendor/mainstay/<file>` from a fixed list, so no request names a path; `no-cache`, no session or cookie). Its views are `resources/views/admin/frame.html` (the document, extended by `dashboard`, `settings`, `account` and `missing`) and `notices.html`. A type edited as a page says so with `ContentType::as_page(heading)`.
- `src/access/` — Tokens, capabilities and who may read, create, update and delete what; the only place that decides it.
- `src/routes/` — Route definitions (`api.rs`, and `media.rs` outside the API's middleware).
- `src/http/handlers/` — Request handlers organized by resource: they read the request and call `src/operations/`.
- `src/operations/` — What each route does once its input is read (entries, globals, drafts, types, paths): the one place content is read or written through the API. A REST handler and an MCP tool both call it, so a new route is added here first and each caller gets the same refusals.
- `src/mcp/` — The MCP endpoint, `POST /mcp`, on `rmcp`: `endpoint.rs` (caller, size, in-flight bound, hands the message to the SDK), `envelope.rs` (the JSON-RPC message, pure), `server.rs` (the SDK's handler), `tools.rs` (the fourteen tools, their arguments and listing), `outcome.rs` (a tool's result).
- `src/http/middleware/` — Global middleware.
- `src/http/json_body.rs` — The bounded JSON body of a write. A handler that writes takes the raw body, so the caller is judged first.
- `src/content/` — The content model: types (entry types, taxonomies and globals), fields, their tables, schema sync, listing and `where` rules, what a create or an update takes, the store, `global.rs` (the one record of a global), `draft/` (drafts: the row, `save.rs`, `view.rs`, `publish.rs`), `draft/` (drafts: the row, `save.rs`, `view.rs`, `publish.rs`), relations (`relation.rs` the shape of a reference, `targets.rs` what a write holds new ones to, `embed.rs` what a read follows), `terms.rs` (the rows behind a terms field), `media/` (the library: `size.rs` the geometry and names of copies, pure; `kind.rs` what is an image or a document; `files.rs` the files and encoding; `store.rs` adding items), `document.rs` (the closed schema of a rich text document), `schema.rs` (the `GET /schema` document: the definitions no type owns, and one document kept per class of caller), `blocks/` (what a block declares and where blocks are in a content; `write.rs` takes one, `read.rs` answers a stored one) and the seed. `content/paths/` is the paths of routed types: `route.rs` (what a type declares and builds, pure) and `mod.rs` (the rows).
- `src/config/` — Application configuration structs.
- `database/migrations/` — Migrations for fixed tables (roles, accounts, tokens, drafts, paths); content tables come from `mainstay:sync`.
- `database/seeders/` — The seeder that loads the contract's seed file.
- `tests/` — Feature and direct component tests (`#[laravel::test]`). `*_committed.rs` run writes over several connections at once on a database of their own (`tests/committed/`), one test to a file.

## Commands

- Run tests: `cargo test` (filter by name, e.g. `cargo test posts`)
- Run app commands: `laravel <command>` (e.g. `laravel route:list`, `laravel list`, `laravel migrate`), or `cargo run -- <command>` if the `laravel` CLI is not installed
- Lint Rust: `cargo clippy --all-targets`
- Format Rust: `cargo fmt`

## Conventions

- Check the installed framework docs first. Never guess Laravel for Rust APIs from Laravel PHP or other Rust frameworks—use the `writing-laravel-rust-apps` skill to locate and read the exact Markdown docs for the installed `laravel-rust` version.
- Check sibling files before adding new code and match the application's existing patterns. Be disciplined about creating new folders—organize cleanly by domain, keep a model's factory and policy in the same file as the model, and group small sets of events or listeners together rather than splitting every type into its own file.
- Keep handlers lean and resource-oriented, using standard CRUD actions (`index`, `show`, `create`, `store`, `edit`, `update`, `destroy`). When an operation doesn't fit those verbs, create a focused sub-resource handler module rather than adding custom verb functions to an existing resource.
- Write expressive, direct, idiomatic Rust. Favor clear domain names, short cohesive functions, and shallow structure over layers of indirection (no speculative repositories or abstract wrappers). Use comments sparingly—only for a non-obvious *why*, never to narrate what the code does.
- Keep tests straightforward and focused on app behavior. Write HTTP feature tests (`app.get`, `app.post`, etc.) with subsystem fakes (`queue::fake`, `mail::fake`, etc.), and test jobs, listeners, and scheduled logic directly in their own test files. Verify changes with real tests rather than throwaway scripts, and do not test framework behavior itself.

## Writes

- Who may write is decided before the body is read; an entry is found (404) before its caller is judged, as the contract orders. The one exception is an update of an entry not written in the default locale, whose body is read for its `locale` first (`Submission::names_locale`).
- A write's transaction opens with a write to the entry's row (`UPDATE ... SET updated_at`), never a read: that row lock makes writers of one entry take turns on PostgreSQL and MySQL, and takes SQLite's write lock without the read-then-write upgrade that SQLite refuses at once. An update stamps `updated_at` a second time once it holds the row, so a writer that waited is never stamped before the one it waited for. Writes run through `transaction_with_attempts`, which runs them again after a deadlock or a busy SQLite.
- An update writes only the fields given, with a plain `UPDATE`; never read a row and write it back whole.
- Trashing sets `deleted_at` and leaves the row, so an id is never given again. Every read goes through `store::entries_of`, which leaves trashed rows out (`store::live_ids`, which only asks whether a target is there, filters them itself).
- New relation references are checked inside the write's transaction, after its first write has taken the lock: a create inserts first, an update and a global stamp first, read what the fields hold, then write the values. A reference already held is not checked again.
- Reads follow relations a level at a time, one query per target type (`content/embed.rs`), through `Caller::readable` of the target's type. A reference that is not embedded is answered as stored, whatever the reason.
- A global is a `ContentType::global` in the same list as the entry types, with its handle as its capability noun (`edit_<handle>`, `edit_globals`; only `edit` and `publish`). Its write (`content/global.rs`) opens with the same kind of write to its row: an `UPDATE`, then, where it matched nothing, `insert_or_ignore` of the row (unique on `site_id`) and the `UPDATE` again. Never read before the row is held: on MySQL a plain read opens a snapshot older than the writer waited for. What a first write inserts is validated before the transaction from one read of the locales written (`global::written_locales`), which is safe because nothing written is ever taken back; a write that lost the race writes only its given fields.
- A terms field is a list relation (`FieldKind::relation`) with rows for storage: reading, target checks and embedding are the relation's, and `content/terms.rs` alone touches `<taxonomy>_entries`. Its rows are replaced inside the entry's write, with the row held. Trashing a term writes nothing.
- A taxonomy is an entry type to every route; only `access/capability.rs` differs, where whatever is asked of a term is `manage`.
- A rich text document is untrusted markup-to-be: `content/document.rs` lists everything a write may hold, and a new node, mark or attribute is added only as the contract adds it. It is stored as the serialization of the value that was checked, in a text column, and is never trimmed, filtered or sorted on.
- The content of a type naming blocks is a `RichText` field that names them. `blocks::held` and `held_mut` are how anything gets at the relations, images and files inside its blocks: go through them, never walk a content elsewhere, and never query per block. A write parses a content once (`blocks/write.rs`), since re-reading a subtree at each level is quadratic; a read (`blocks/read.rs`) must take whatever is stored and never fail, and holds a stored value to its type only, not to constraints.
- Only the draft routes read `mainstay_drafts`: a held value must never reach another route, an error message or a caller who may not save the draft. A save, publish and discard open with a write to the draft's row (an upsert makes an entry's or global's one draft in the same statement). A publish then holds the entry or global before its first plain read, reads the draft with `lock_for_update` (which opens no MySQL snapshot), and writes through `store::create`, `store::update` and `global::write` inside its own transaction.
- Paths are built by `paths::rebuild` once, at the end of a write's transaction, with the entry's row held (a publish runs `store::insert` and `store::apply` for its steps and rebuilds after the last), and given back by a trash. The unique index on locale and path decides who holds one: never look first. A path refusal names neither the path nor its locale. `GET /path` answers what the caller may not read as nothing there.
- Images and files are ids in a column, not relations. `content/embed.rs` shows them in every payload with one query, and is the only way an item reaches a response; writes check them in `content/targets.rs`.
- An original is read only to make copies. A media route never builds a path from the request: it compares the name with the item's own (`media::Item::served`) and reads the computed one. Every file is written through `media::files::write` (rename into place). Encoding and decoding run in `task::spawn_blocking`, and never on a request.
- Values reach SQL as bound parameters only, through the `db` builder.
- `/types` input and `/schema` are two views of one declaration: `Field::input_schema` is what a write may give, `Field::payload_schema` is that and, beside it, what a read puts in place of ids (`payload::payload_schema` makes a type's definition from it). A new field kind is described in both, in `field.rs` alone; never write schema JSON by hand elsewhere.
- What a caller is told depends on `Audience` (which types it reads) and on which types' internal fields it sees, and on nothing else: `schema::document` keeps one document per such class, so a new input to the document must go into that class key. A reference to several types names them only to an audience that reads every one; a private handle is never in what nobody is told.

## MCP

- A tool is a route: it calls the operation its REST handler calls, never `store`, `global` or `draft` directly, and never judges a caller itself; a new tool or route takes its logic from `src/operations/`. Operations take the caller and the input as REST gives it (query values as text, a write's body raw), so an MCP argument is turned into that text and one rule reads it.
- The caller is judged before the body is read (the endpoint takes `Caller` first) and before the SDK is reached; an arguments object is never parsed into a tree, since a number or document must reach its field as written. Nothing a client sends may give a 5xx, `-32603`, a panic or a hang: a failure no route would refuse with is reported and told to the caller as an error result.
- The SDK spawns the task its handler runs on, outside the request's context: re-enter it (`Context::scope`) before any operation, and spawn through `laravel::task::spawn` so a panic is a result.
- Which protocol versions are served is the owner's to change; the contract's suite asks for each by name.

## Skills

Load the relevant skill under `.agents/skills/` when working on these areas:

- `writing-laravel-rust-apps` — Locating version-matched framework docs, application structure, resource handlers, action functions, and Rust style.
- `database-and-models` — Models, typed queries, relationships, forward-only migrations, schema builder, and factories.
- `validation-and-input` — Typed request bodies (`Valid<T>`), query structs (`Query<T>`), authorization hooks, and custom rules.
- `auth-and-authorization` — Session/request authentication, auth pages, `#[policy]` structs, and permission checks.
- `queues-and-workflows` — Queued jobs, durable workflows, events, listeners, and scheduled tasks.
- `testing-laravel-rust-apps` — Writing feature tests, database/factory/seeder setup, faking subsystems, and testing jobs and scheduled code directly.
- `upgrading-laravel-rust` — Upgrading `laravel-rust` to the latest release and applying applicable changes from the bundled `docs/upgrade.md`.
