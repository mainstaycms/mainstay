# Laravel for Rust Application

This is the Mainstay content API as a Laravel for Rust application. It has no frontend; the admin is the shared TS bundle.

## Project Layout

- `src/app.rs` — Application configuration (`Application::configure()`), migrations, routing, and middleware.
- `src/content_types.rs` — The content types a site declares; a real site replaces this file.
- `src/console/` — Console commands (`mainstay:sync`, `mainstay:token`).
- `src/access/` — Tokens, capabilities and who may read and create what; the only place that decides it.
- `src/routes/` — Route definitions (`api.rs`).
- `src/http/handlers/` — Request handlers organized by resource.
- `src/http/middleware/` — Global middleware.
- `src/http/json_body.rs` — The bounded JSON body of a write. A handler that writes takes the raw body, so the caller is judged first.
- `src/content/` — The content model: types, fields, their tables, schema sync, listing and `where` rules, what a create takes, the store and the seed.
- `src/config/` — Application configuration structs.
- `database/migrations/` — Migrations for fixed tables (roles, accounts, tokens); content tables come from `mainstay:sync`.
- `database/seeders/` — The seeder that loads the contract's seed file.
- `tests/` — Feature and direct component tests (`#[laravel::test]`).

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

## Skills

Load the relevant skill under `.agents/skills/` when working on these areas:

- `writing-laravel-rust-apps` — Locating version-matched framework docs, application structure, resource handlers, action functions, and Rust style.
- `database-and-models` — Models, typed queries, relationships, forward-only migrations, schema builder, and factories.
- `validation-and-input` — Typed request bodies (`Valid<T>`), query structs (`Query<T>`), authorization hooks, and custom rules.
- `auth-and-authorization` — Session/request authentication, auth pages, `#[policy]` structs, and permission checks.
- `queues-and-workflows` — Queued jobs, durable workflows, events, listeners, and scheduled tasks.
- `testing-laravel-rust-apps` — Writing feature tests, database/factory/seeder setup, faking subsystems, and testing jobs and scheduled code directly.
- `upgrading-laravel-rust` — Upgrading `laravel-rust` to the latest release and applying applicable changes from the bundled `docs/upgrade.md`.
