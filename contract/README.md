# Contract

What the PHP, Rust and Go apps share. Each app is native and shares no backend code; parity means
every app passes the same black-box suite over HTTP.

- `api.openapi.yaml`: the content API's routes, parameters and refusals, extracted from the PHP
  package. PHP is the reference until the suite is complete, then the suite is.
- `content-model.md`: the content model so far (entries with scalar fields, locales, tokens and
  who may read what, `where` filtering, creating, updating, translating and trashing entries and who
  may, reading and writing globals, relation fields and `depth`, taxonomies, their terms and terms
  fields, rich text fields and every entry's implicit `content`, drafts saved, read, published and
  discarded and who may, paths: the route a type declares, the path each entry answers to in each
  locale, what a path may not be and `GET /path`; media: image and file fields, an image's copies, how a
  read answers and a write names them, and the route that serves their files; blocks: the site blocks a type
  names, held in its content with their data as fields of their own, nested, read and written; `GET /schema`: the
  JSON Schema 2020-12 of every payload a caller may be handed, what of it is fixed and what is each app's own; MCP:
  `POST /mcp`, the same operations as fourteen tools over JSON-RPC, what a client sees on the wire), with
  the PHP source of each rule and the PHP behaviour not copied.
- `identity.md`: identity for the admin (slice 17): accounts and roles, signing in and out, the session cookie, the form
  token, forgotten passwords and invitations by mail, how passwords and reset tokens are kept, and the PHP behaviour not
  copied.
- `admin-frame.md`: the admin frame (slice 18): what parity means for a server-drawn page (hooks and data, not markup),
  every signed-in page's document, top bar, navigation by capability, command centre, user menu and breadcrumb, the
  dashboard shell, the settings screen, the account page, the admin's not-found, serving the shared build
  (`packages/cms/dist`) unchanged, language and theme, and the PHP behaviour not copied.
- `admin-lists.md`: entry lists and the trash (slice 19): a type's list and its trash, their rows, columns, search,
  status filter, sorting, paging and language, a row's actions, the selection moved to the trash, restoring and deleting
  for good, who is offered and allowed each, the empty screens, the messages, and the PHP behaviour not copied.
- `fixtures/seed.json`: the types, blocks, media, entries, roles, accounts and tokens every app serves for the suite.
- `fixtures/identity.json`: the accounts that sign in (fixed ids, fake passwords, optional `grants` and `denials`) and
  their extra roles, for `suite-admin`.
- `fixtures/media/`: the files of the seed's media, small and committed.
- `suite/`: the black-box suite (vitest, TypeScript, no dependency beyond the repo's vitest). It checks `/schema` with
  an evaluator of its own (`suite/jsonschema.ts`) of the closed vocabulary "Schema" allows, not with a validator package,
  and speaks MCP with a JSON-RPC client of its own (`suite/mcp.ts`), not an MCP SDK.
- `suite-admin/`: the admin suite, identity, the frame and the lists (vitest, TypeScript, nothing beyond vitest, Node and the
  repository's jsdom): a browser of its own (`suite-admin/browser.ts`, plain HTTP with a cookie jar, redirects not
  followed), an SMTP mail sink of its own (`suite-admin/mail.ts`), pages parsed with jsdom and the served admin script
  mounted in it (`suite-admin/frame.ts`). No headless browser yet.
- `php/`: the PHP reference app: the fixture types, the seed loader, a server and its `artisan`. It keeps
  media in `php/storage/` (gitignored). It
  loads the site plugin as shipped, which gives entries their paths, and the MCP plugin, which serves `POST /mcp`; the
  site plugin's catch-all route, which
  renders public pages, leaves the API's paths to the API (`content-model.md`, "PHP behaviour not
  copied", 110).

Still to extract: the export/import format, and the rest of the API beyond reading entries and types,
creating, updating and trashing entries (blocks in their content included), reading and writing globals,
drafts, finding an entry by its path, reading media and serving its files, `/schema`, and MCP.

## Running the suite

From the repository root, with the app under test already serving the seed:

```
MAINSTAY_BASE_URL=http://127.0.0.1:8080/api/mainstay pnpm exec vitest run --config contract/suite/vitest.config.ts
```

`MAINSTAY_BASE_URL` is the API root, prefix included, with no trailing slash needed. The suite has
its own config and is not picked up by `pnpm test`.

The suite **writes entries**: it creates them in `sample`, `scrap`, `link`, `card`, `essay`, `page`,
`brief`, `gallery`, `landing` and the taxonomy `label`, and updates, translates and trashes only the ones it created, and it saves, publishes
and discards drafts of those types, so what it reads of the other types is the seed's. Its files run one
after another, since more than one writes and counts what is there. Load the seed with the app's own seed command
before each run, as CI does. The suite does not assume the two types empty, but it also **writes the
globals** `banner` and `vault`, which the seed leaves unwritten and the first tests of `globals.test.ts`
need unwritten, and the globals `board`, `notice`, `ticker` (which `drafts.test.ts` needs without a draft too)
and `emblem`, likewise, and `slogan`, which only `mcp.test.ts` writes. It fetches media files from the addresses payloads give, so the media route must be
reachable at the host of `MAINSTAY_BASE_URL`, and it sends a few requests byte for byte (paths holding `..`)
to that host. A global cannot be taken back to unwritten, so a second run without reseeding fails those tests
alone.

`MAINSTAY_TOKEN_COMMAND` (default none) is the app's `mainstay:token` as a command line split on
spaces, run from the repository root against the same database as the app under test, for PHP
`php contract/php/artisan.php mainstay:token`. With it the suite checks the command too, and that
**writes tokens**; without it those tests are skipped.

## Running the admin suite

From the repository root, with the app under test serving the seed and `fixtures/identity.json`, and sending its mail
over SMTP to `127.0.0.1:<port>`:

```
MAINSTAY_ADMIN_URL=http://127.0.0.1:8080/admin MAINSTAY_SMTP_PORT=2525 pnpm exec vitest run --config contract/suite-admin/vitest.config.ts
```

`MAINSTAY_ADMIN_URL` is the admin root, prefix included. `MAINSTAY_SMTP_PORT` is where the suite's sink listens while a
file that reads mail runs; the app is configured to send there (nothing listens between those files, so an app must
not mail on its own). The app's configured origin (`APP_URL`) must be the origin of `MAINSTAY_ADMIN_URL`, since mailed
links are checked against it. The admin's stylesheet and script are fetched from the addresses its pages name, so they
must be reachable from the suite. Files run one after another. The suite **signs in, changes passwords, names and
emails, locks an
account's sign-in and another's current-password check for a minute, and moves entries of `story`, `person`, `dossier` and
`tag` to the trash, restores them and deletes them for good**, so reseed (and restart the app, which keeps its
sessions and throttles until then)
before each run.

## Running the suite against PHP

From the repository root, after `composer install` and `pnpm install`:

```
php contract/php/prepare.php
php -S 127.0.0.1:8080 contract/php/server.php
```

and, in another shell:

```
MAINSTAY_BASE_URL=http://127.0.0.1:8080/api/mainstay pnpm exec vitest run --config contract/suite/vitest.config.ts
```

For the admin suite, start the server with `APP_URL=http://127.0.0.1:8080` and `MAIL_PORT=2525` and run it as
above with `MAINSTAY_ADMIN_URL=http://127.0.0.1:8080/admin MAINSTAY_SMTP_PORT=2525`. Without `MAIL_PORT` PHP writes mail
to its log. Sessions and the throttles are files under `contract/php/storage/`, emptied by `prepare.php`. The
server answers the admin's build (`packages/cms/dist`) at `/vendor/mainstay/`, where a host's web server would.

The database is SQLite in `contract/php/database.sqlite`. For a server, give both PHP commands
`DATABASE_URL`, `postgres://user:password@host:port/database` or `mysql://...`.
**`prepare.php` drops every table of that database**, so point it at one of its own.

## What each app provides

- Serve the API of `content-model.md` under a prefix, to nobody and to bearer tokens: reading,
  creating, updating and trashing entries, reading and writing globals, relations read to a `depth`,
  and terms: a taxonomy's served as entries, written with `manage`, and terms fields written,
  read and filtered on; rich text documents, `content` included, checked against the closed schema,
  stored and answered as written; drafts of entries and globals, saved, read, published and discarded
  with the capabilities of the write they become, and never seen by any other route; paths, built from a
  type's route by every write, refused where a value is no path segment or the path is taken, too long
  or answered by something else, read as `uri` and looked up by `GET /path`; image and file fields, read
  with every copy of an image, a restricted item as its id alone to a caller without a token, and written
  by id; blocks in the content of a type that names them, each checked against its declaration, its data
  written and read as fields of its own (relations to a depth, images with their copies, a restricted item as
  its id to nobody), what a write never stores left out of a read; `GET /schema`, one definition at each readable
  type's handle that takes every payload the caller is handed and refuses a key added or left out, in the closed
  vocabulary, for nobody the public types and for a token every type with the internal fields it sees, as `/types`
  says, naming no private type to nobody (a reference to several types, one of them private, has any string as its
  `type`, in `/schema` and `/types` alike), `Cache-Control` `private` or `no-store`; and, outside the prefix, the media route, which serves copies (`Content-Disposition: inline`,
  no filename) and documents, public ones to anyone and restricted ones by a signed address, which only a
  read with a token hands out, and never an original.
- Serve `POST /mcp` under the same prefix, behind the same tokens, as `content-model.md`, "MCP" says: stateless
  Streamable HTTP, one JSON-RPC message a POST answered by one `application/json` object (202 for a notification),
  the initialize family (`2025-06-18`, `2025-11-25`) and `2026-07-28` both, `initialize`, `ping`, `tools/list`,
  `tools/call` and `server/discover`, and the fourteen tools, each answering what its REST route answers the same
  caller and refusing what it refuses as a 200 result with `isError`, never more. Whether by hand or on an MCP SDK
  (rmcp, the Go SDK) is each app's own; asking for an SDK is a new dependency. Which protocol versions are served is
  the owner's to change: the suite asks for each of the three by name.
- Resize images itself: every copy `content-model.md`, "Media", "Sizes and copies" names, a block's image fields'
  sizes included, cut around the
  focal point, turned upright by the EXIF orientation, in AVIF and WebP, with no metadata. The bytes are
  the app's own; their format, dimensions, names and crop are compared.
- Provide `mainstay:token` as `content-model.md` says.
- Serve identity under an admin prefix as `identity.md` says: the sign-in form and `POST /login` with its throttle,
  `POST /logout`, the `mainstay_session` cookie and the remember cookie, the form token and its `419`, a forgotten
  password asked for, mailed and chosen, `POST /users/{id}/invite`, every session of an account ended when its password
  changes, and `GET <admin>` naming the account signed in with a sign-out form; send mail over SMTP to a configured host
  and port, with links at the configured origin (`APP_URL`), never the request's `Host`; keep reset tokens as
  `hex(sha384(token))`; make the first account with a command of its own on the server.
- Hash account passwords with Argon2id at the parameters `identity.md` "Passwords" fixes, stored as the PHC string
  `$argon2id$v=19$m=47104,t=1,p=1$<salt>$<hash>`, and accept no other kind of hash.
- Load `fixtures/identity.json` after the seed: its roles, then its accounts at their ids, each hash made by the seed
  command from the plain fake password, as any password is hashed (`null` is an account with no password).
- Declare the types of `fixtures/seed.json` in its own code, and create their tables with its
  `mainstay:sync`.
- Before the suite runs, hold exactly the entries of `fixtures/seed.json`, loaded on boot or by a
  seed command of the app's own, which in Rust and Go loads entries, roles, accounts and tokens and
  refuses a file whose types are not the declared ones. The file holds `locales` (the content locales, the default
  first), `types` (handle, label, plural, public, fields; a global has `shape: "global"` and no plural, a field with `localized: true` where it differs
  between locales and `internal: true` where only some may see it) and `entries` by type handle, each entry with its fixed `id`, `createdAt`, `updatedAt`,
  `fields` (the shared fields) and `translations` (by locale, the localized fields). A field may
  declare `max` (text), `min` and `max` (integer, number) and `default`, which a create holds it to
  ("Declaring a type", "Create"), and a localized field's `default` holds in a translation an update
  adds ("Update"). A field of `type: "relation"` declares `to` (target handles) and `many`, and a seeded
  entry's relation holds references by fixture id, which the seed command stores after loading every
  entry ("Relations", "The fixture relations"). A taxonomy has `shape: "taxonomy"` and a plural; a field of
  `type: "terms"` declares `of` (the taxonomy's handle), and a seeded entry's terms field holds term ids by
  fixture id, in order, which the seed command stores after every entry is loaded ("Taxonomies", "The
  fixture taxonomies"). A field of `type: "richText"` holds a document ("Rich text"). A type may declare
  `route`, one pattern or an object of one per locale ("Paths", "The fixture paths"); `page` and `brief`
  do, and the seed holds no entry of either, so a seed command builds no paths. `blocks`, beside `types`,
  declares the site blocks (`handle`, `fields` as a type's, and optionally `blocks`, the handles a block holds
  inside it, and `text`), and an entry type may name the blocks its content holds at its top level with
  `blocks` ("Blocks", "Declaring blocks"); `landing` (routed, no entries) and `showcase` do. A seed command stores
  the `content` of a type naming blocks **as given, unchecked**: showcase 2 holds blocks no write takes, which a
  read leaves out ("Blocks", "The fixture blocks"; PHP: `php/prepare.php` writes it into the translations' rows). It stores a
  shared rich text value that is no document as given too: essay 1's required `lede` is `42`, which a read answers as
  null ("Rich text", "The fixture rich text"; PHP: `php/prepare.php` writes it into the main row). `sample`, `scrap`,
  `link`, `card`, `page`, `brief` and `label` have no entries, `essay` has one, the
  globals `banner`, `vault`, `board`, `notice`, `ticker` and `slogan` are not written, and there are no drafts: the
  suite writes to them, and there is no way to seed a global. An entry is
  written in exactly the locales `translations` names. `title` is implicit on an entry type, localized and in every
  translation, and so is `content`, rich text, which no seeded entry holds (null); a field absent where it belongs is null (a relation list `[]`). Ids and stamps are stored as given, not
  generated.
- Hold the seed's `media` before its entries: each file of `fixtures/` read, hashed, kept, and for an
  image decoded, turned upright and copied at every declared size, then stored under the fixture's id,
  restricted or trashed as it says (`content-model.md`, "Media", "Seeding media"). A field of
  `type: "image"` declares `sizes` (name: `[width]` or `[width, height]`), one of `type: "file"` may declare
  `accept` (extensions). An entry's image and file fields hold media ids, stored as given, trashed and
  unknown ones too. `album` holds media in the seed; `gallery`, whose `album` relation embeds an album, has
  no entries and the global `emblem` is not written: the suite writes them.
- Access in the file: `roles` (`name`, `capabilities`; `administrator` and `editor` are PHP's own,
  repeated there), `users` (`email`, `name`, `role` by name, `grants`, `denials`; no password: those
  that sign in are `fixtures/identity.json`'s) and `tokens` (`key`, the suite's and the stored token's name; `user`, an email;
  `capabilities`; `secret`). The secrets are fake test values, `mst_FakeTestToken...`, public in this
  repository: **never load this file into anything real.** A seed command stores only
  `hex(sha384(secret))`, never the secret, and inserts the rows as given rather than minting, which
  would pick another secret and refuse some of these states (a `*` token on an account without `*` is
  what a demotion leaves). PHP: `php/prepare.php` stores `Tokens::hash($secret)` in
  `mainstay_tokens.token`.
- The port and prefix are the app's own choice; the suite learns them only from `MAINSTAY_BASE_URL`.

## Databases

The Rust and Go apps run on PostgreSQL, MySQL and SQLite, picked by the scheme of `DATABASE_URL`,
and CI runs their tests and the suite on all three. SQL Server, which PHP supports, is a stated gap:
neither framework supports it. MariaDB is not tested.

As in PHP, each type has a table `<handle>` and a sibling `<handle>_locales`, unique on
`(parent_id, locale)`, and `title` is localized. PHP keeps an entry's terms in its taxonomy's
`<handle>_entries` (term, entry type, entry id, position); how the Rust and Go apps keep them is their
own. PHP keeps paths in the site plugin's `uris` (site, locale, path, entry type, entry id; unique on
site, locale and path, and on entry type, entry id and locale); the Rust and Go apps keep them as their
own, as long as the database decides which of two writes racing for one path takes it. Rust and Go do not create PHP's `site_id`,
`published_by` or `template` columns. They keep an entry's owner (the account that created it, none for
a seeded entry) and whether it is trashed, as PHP's `owner_id` and `deleted_at` do; how is their own. Their `mainstay:sync` creates missing
tables and columns, drops and retypes nothing, and fails on a column that differs from the declaration.
