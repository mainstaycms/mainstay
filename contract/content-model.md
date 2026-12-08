# Content model, slices 1, 2b and 3

The language-neutral model of what every Mainstay app serves: read-only entries,
scalar fields only (slice 1), in more than one content locale (slice 2b, "Locales"), to nobody or to
an API token (slice 3, "Access"). Read off the PHP package (`packages/cms/src`); citations are `file:line`
there. Out of scope and so unspecified: writes, login, admin screens, drafts, relations, media, blocks, rich
text, globals, taxonomies, `depth`, `where`, `/schema`, `/path`, MCP. An app may ignore a query
parameter it does not know (`where`, `depth`); the suite never sends one.

## Routes

All under the API prefix (`api/mainstay` in PHP, `MAINSTAY_API_PREFIX`, `config/mainstay.php`).
Every response is JSON with `Content-Type: application/json`. Requests send `Accept: application/json`.

| Route | Answer |
| --- | --- |
| `GET /` | `{"name":"mainstay","version":"<non-empty string>"}` (`routes/api.php:15-18`) |
| `GET /types` | `{"data":[description, ...]}`, the types the caller may read, in declaration order (`ApiController.php:32-35`, `Operations.php:44-47`) |
| `GET /types/{type}` | one description, not wrapped (`Operations.php:49-55`) |
| `GET /entries/{type}` | `{"data":[payload, ...],"meta":{...}}` |
| `GET /entries/{type}/{id}` | one payload, not wrapped |

## Declaring a type

A type is declared by

- `handle`: the name in URLs and in `payload.type`. Lower snake_case, `[a-z][a-z0-9_]*`; Rust and Go
  allow at most 48 characters, so that table and index names fit the databases. PHP derives
  it from the class name with `Str::snake` (`ContentType.php:38-41`).
- `label`: the singular, human name (`Operations.php:170`, `Navigation.php:158-166`: the class name as a
  headline, so `BlogPost` is "Blog Post"). Declared outright here so no app has to inflect.
- `plural`: the noun of the type's capabilities, `edit_<plural>`. PHP inflects the handle in English
  (`Capabilities.php:172-188`: `article` is `articles`, `blog_post` is `blog_posts`); declared outright
  here for the same reason.
- `public`: whether nobody may read it, see "Access" (PHP's `#[PublicRead]` on the class).
- `fields`: a list of `{name, type, required}` (plus `options` for `select`, and `localized: true`
  for a field that differs between locales, `Field.php:88`). Any field type may be localized, and any
  declared field may be `internal: true` (PHP's `#[Internal]`, `Field.php:99`, `123-132`), see "Access".

Every type also has an implicit field `title`, `text`, required and localized, which a declaration
does not list (`Entry.php:30-31`). There are only entry types: `shape` is always `"entry"`.

A field `name` is camelCase `[a-z][A-Za-z0-9]*`, in Rust and Go at most 63 characters once
snake_cased. Names are unique within a type and may not be
reserved. Reserved (`ContentSchema.php:84-88`, `Schema.php:46-50`, `Payload.php:26-40`), compared after
snake_casing the name: `id`, `type`, `locale`, `uri`, `created_at`, `updated_at`, `deleted_at`,
`site_id`, `parent_id`, `owner_id`, `published_by`, `template`, `missing`; and `title` (implicit)
and `content` (PHP's rich-text field, which slice 1 does not have, so no slice-1 type may claim it).
A handle may not begin `mainstay_` or end `_locales` or `_entries`, nor be one of `sites`, `uris`,
`migrations`, `agent_conversations`, `agent_conversation_messages` (tables PHP or its plugins keep:
`ContentSchema.php:90-92`, `SitePlugin.php:46`, `ChatPlugin.php:120`) or `media`, `login`, `logout`,
`users`, `roles`, `account`, `dashboard`, `settings` (segments of PHP's admin: `Mainstay.php:47`,
`157`). PHP refuses only the `mainstay_` names it keeps, and also a handle that is a plugin's or one
whose capability names are taken (`Mainstay.php:140-170`). The other apps refuse the whole prefix and
the listed names, so a type moves between apps.

### Field types

| `type` | JSON value | JSON Schema fragment (`input`) | PHP |
| --- | --- | --- | --- |
| `text` | string, at most 255 characters | `{"type":"string","maxLength":255}` | `Text.php:51-54` |
| `textarea` | string, unbounded, may hold newlines | `{"type":"string"}` | `Textarea.php:37-40` |
| `integer` | whole number | `{"type":"integer"}` | `Number.php:77-83` over `int` |
| `number` | any finite number | `{"type":"number"}` | `Number.php:77-83` over `float` |
| `boolean` | `true`/`false` | `{"type":"boolean"}` | `Boolean.php` |
| `date` | `YYYY-MM-DD` | `{"type":"string","format":"date"}` | `Date.php` |
| `moment` | RFC 3339 UTC, `YYYY-MM-DDTHH:MM:SSZ` | `{"type":"string","format":"date-time"}` | `Date.php:174-177` |
| `select` | one of the field's `options`, a string | `{"type":"string","enum":[...options]}` | `Select.php` |

Why this set: each is a single column holding a JSON scalar, needs nothing else to read (no
rows of its own, no loaded neighbour, no stored tree), and orders totally, so every one can be
sorted on. `Number` is two types here because PHP picks integer or float from the property's
PHP type (`Number.php:77-83`), which a declaration in another language needs said outright.
`select` is included although slice 1 has no write to validate it against, because a closed list
of strings is as scalar as text. Left out: `richText`, `content` (documents), `image` (a media
row), `relation`, `terms` (rows of their own), `blocks` (a stored tree). PHP's JSON-kept fields
cannot be sorted either way (`ContentStore.php:1946-1948`).

PHP's own `textarea` column holds at most 64 KB on MySQL, so a longer value is unspecified there.

Moments are UTC to the second, `Z`, never an offset and never fractional seconds
(`Date.php:174-177`). Apps store and compare them as instants. A `date` is a calendar day with no
zone.

### Required and optional

`required: true` means the field is never null in a payload. `required: false` means it is null
where nothing is stored. PHP derives the same from the property being nullable
(`Field.php:274-277`, `Field.php:358-365`); a PHP field that is required and nullable at once
is a write-time distinction slice 1 has none of. A stored empty or whitespace-only string in an
optional field reads as `null` (`Field.php:404-407`; PHP's `trim`, so ASCII whitespace), so a seed never holds one.

### The type description

```json
{"handle":"blog_post","label":"Blog Post","shape":"entry","routed":false,"public":true,
 "input":{"type":"object","title":"BlogPost","properties":{...},"required":[...],"additionalProperties":false}}
```

`routed` is false and `public` is the type's, the same for every caller (`Operations.php:166-182`). `input` is the JSON
Schema of the payload's fields (`Mainstay.php:493-514`): `properties` has `title` and every
declared field the caller may see (an internal one is in neither `properties` nor `required` for
anyone else), with the fragment above; an optional field's `type` becomes `[type, "null"]` and
a `select`'s `enum` gains `null` (`Field.php:321-341`). `required` lists every property
name, optional ones too, in any order, since JSON Schema asks for the key, not for a value
(`Mainstay.php:504-512`). `title` is the handle in StudlyCase (`BlogPost`).

## The entry payload

Keys, in this order, then the fields in declaration order with `title` first (`Payload.php:24-40`):

```json
{"id":101,"type":"article","locale":"en","uri":null,"createdAt":"2026-01-01T09:00:00Z","updatedAt":"2026-01-05T12:00:00Z","title":"Alpha","slug":"maple", ...}
```

- `id`: integer, unique within a type, not across types.
- `type`: the handle.
- `locale`: the locale read, `en` or `nl`, see "Locales" (`Payload.php:30`).
- `uri`: `null`, since no slice-1 type is routed (`Payload.php:31`, `ContentStore.php:1106`).
- `createdAt`, `updatedAt`: moments, never null for a stored entry (`Payload.php:34-38`).
- Every field is present, null where optional and unset; none is ever left out, except an internal
  field from a caller who may not see it, whose key is absent (`ContentStore.php:2520`).

JSON key order is not part of the contract. A key not listed here is a failure: the suite compares
payloads whole.

## Locales

The content locales are `en`, the default, and `nl` (`mainstay.locales`, `config/mainstay.php:63`,
`Mainstay.php:701`; the first is the default). `?locale=` picks the one both `/entries` routes read
(`ApiController.php:52`, `59`).

- Absent or empty is `en`. PHP's own default is the application's locale, `App::getLocale()`
  (`ContentStore.php:1610-1623`), which the reference app sets to `en`; no request header changes it,
  `Accept-Language` included.
- The value is trimmed first, as `sort` is (`TrimStrings`, then `ConvertEmptyStringsToNull`,
  `Foundation/Configuration/Middleware.php:523-524`), so `%20nl%20` and `%C2%A0nl` are `nl` and `%20`
  alone is `en`.
- Otherwise it is exactly `en` or `nl`, or a 422: `de`, `EN`, `Nl`, `nl-NL`, `en_US`, `en,nl`, `*`,
  `0` and `null` are refused. This holds whatever there is to read: an empty type, a page past the
  last.
- `/`, `/types` and `/types/{type}` ignore `locale`, unknown values too. A description says nothing
  about locales: no `localized` key, and labels are not translated.

An entry has one value of each shared field and, per locale it is written in, one value of each
localized field (`ContentSchema.php:130-150`: two tables, one row per entry and locale). It exists in
a locale only if it is written in it; it may be written in `nl` and not in `en`. There is no fallback
(`ContentStore.php:1712-1743`, an inner join on the locale's row):

- A listing holds only the entries written in the locale, and `total` and `lastPage` count only
  those. A type with none is one empty page.
- `/entries/{type}/{id}` for an entry not written in the locale is a 404, `en` included.
- A localized field the translation leaves unset is `null`, whatever another locale holds.
- `id`, `createdAt`, `updatedAt` and every shared field are the same in every locale. `locale` in the
  payload is the locale read.
- Sorting is over the entries of the locale. A localized field sorts by that locale's value, null
  last, under every rule below; ties still fall to `id`.

## Listing

`GET /entries/{type}?sort=&page=&perPage=&locale=`

- `page`: whole number at least 1, default 1 (`ApiController.php:50`, `Operations.php:69-71`).
- `perPage`: whole number from 1 to 100, default 15 (`ApiController.php:51`,
  `Operations.php:28-29`, `65-67`, `ContentStore.php:144-147`).
- A parameter that is absent or the empty string is not given (`ApiController.php:175-181`).
- Otherwise it is a whole number or a 422: `abc`, `1.5`, `1e1`, `true` are refused
  (`ApiController.php:183`). PHP's `FILTER_VALIDATE_INT` also lets `+1` and ` 1` through; the
  contract says only `-?[0-9]+` is a whole number and the suite does not send the others.
- A page past the last is not an error: `data` is `[]`, `meta.page` is the page asked for, and
  `total` and `lastPage` are those of the type. This holds up to the largest whole number a
  64-bit signed integer carries, `9223372036854775807`, whatever `perPage` is, so `page * perPage`
  past that is no business of the caller.
  A number past that is not a whole number any app can hold, so its answer is unspecified.
- A `;` is no separator: `sort=title;drop` is the one key `title;drop` and `perPage=10;5` is the
  value `10;5`, so they are a 422 as an unknown key and a non-whole number. PHP's query parsing
  splits on `&` only, and `ApiController.php:175-183` reads the value as given (observed: 422 for
  all four).
- Response: `{"data":[...],"meta":{"page":int,"perPage":int,"total":int,"lastPage":int}}`
  (`Operations.php:75-78`). `perPage` is the size asked for or defaulted, `total` the entries of the
  type in the locale read, `lastPage` is `max(1, ceil(total / perPage))`, so an empty type is one empty page.

### Sort

`sort` is a comma-separated list of keys (`Operations.php:185-188`): each key trimmed, empty ones
dropped, so `""`, `","` and `" , "` are no sort. The ends of the whole value are stripped of Unicode
whitespace: `%C2%A0title` (no-break space) and `%E2%80%83title` (em space) are the key `title`. That is
Laravel's global `TrimStrings` middleware, which strips the query value with `Str::trim` (`\s` and some
invisible characters under `/u`). Around each key PHP's own `trim` strips ASCII only; whether an app
strips non-ASCII whitespace next to a comma is unspecified
(`Foundation/Http/Middleware/TrimStrings.php:73`, `Support/Str.php:1721-1733`, registered by
`Foundation/Configuration/Middleware.php:523`). The suite sends only the two spaces above; the
exact set of characters beyond them is unspecified. A key is a field name, `id`, `createdAt` or
`updatedAt` (`ContentStore.php:71`, `1926-1951`), `-` before it for descending, so `-views,title`
is views descending then title ascending. Multi-key is supported and compared left to right.

- Absent values (null) sort last, whichever the direction (`ContentStore.php:1904-1910`). Not copied
  from the database: PHP spells it out because Postgres and the others differ.
- What ties on every key is ordered by `id` ascending, unless `id` is itself a key
  (`ContentStore.php:1701-1709`). So no sort at all is `id` ascending, and a page never repeats a row.
- Booleans: false before true. Numbers numerically; `id` as a number; dates, moments, `createdAt`
  and `updatedAt` chronologically.
- Text (`title`, `text`, `textarea`, `select`) is ordered by the database's collation, see below.
- Refused with 422: a key that is not one of the above or that is an internal field the caller may
  not see ("Access"), in any case (`Title`), a key of another
  type, `uri`, `type`, `locale`, a lone `-` (`ContentStore.php:1936-1938`), and a key named twice in
  any direction (`title,-title`) (`ContentStore.php:1691-1695`).

### Text order is the database's

An app sorts text in the database, under the collation the database or column has
(`ContentStore.php:1904-1910` names none). The contract fixes no text order, so two apps, or one app
on two databases, may order mixed-case, accented, non-Latin or punctuated values differently: whether
`"Zoe"` comes before `"alpha"` or `"Éclair"` is unspecified, and so is whether two different strings
(`"a"` and `"A"`) compare as equal.

What holds on every database:

- Descending is the reverse of ascending between values the collation holds unequal.
- Keys are compared left to right: a later key orders only what ties on every earlier one.
- Identical strings tie, as do any others the collation holds equal; ties fall to the next key and
  at last to `id` ascending, as above, whichever direction the text key has.
- Null sorts last, whichever the direction.
- A text field orders the same way in every request to one database, so pages never overlap.

The suite asserts a particular order between two strings only for values of its own seed, chosen to
sort alike under the collations it has been run on. Plain ASCII words are no guarantee: Lithuanian
sorts `y` between `i` and `j`, Estonian sorts `z` between `s` and `t`.

## Access

Read access only. Who may write, publish or delete is not specified.

### Who the caller is

The one credential is `Authorization: Bearer <secret>` (`AuthenticateToken.php:26-49`). The scheme
name is matched in any letter case and one space follows it. A token is read from nowhere else: not
the query string, not the body, not a cookie.

- No `Authorization` header, or one of another scheme (`Basic ...`, a bare secret): **nobody**. Not a
  401 by itself, so a proxy's basic auth in front of the API does not break public reads.
- `Bearer <secret>` for a stored token: that token's account, limited by the token.
- `Bearer <anything else>`: **401**, never a fall back to nobody, on a public type too
  (`AuthenticateToken.php:36-40`). Unknown, mistyped, revoked and a secret not starting `mst_` are
  all this one case.

That 401 comes before everything the API itself refuses: unknown type, unknown entry, bad `page`,
`perPage`, `sort` or `locale`, and on `/` too. It does not come before routing: a path that is no
route (`/entries/article/abc`) is still 404 and invalid UTF-8 still 400, whatever the header.

### Secrets and storage

A secret is `mst_` and 48 random characters from `[A-Za-z0-9]`, from a cryptographically secure
source (`Tokens.php:55`, `Str::random`). Only `sha384(secret)`, the whole secret, prefix included,
as 96 lowercase hex characters, is stored, uniquely (`Tokens.php:94-97`, the tokens migrations). A
request is looked up by hashing what was sent and matching that column (`Tokens.php:87-92`), so the
secret is never compared as a string and its case matters.

A token has an account, a name and a list of capabilities. It has **no expiry**. It is revoked by
deleting its row, and goes when its account does (foreign key, cascade); the next request with it is
a 401. PHP revokes from the admin's Tokens screen or `Mainstay::tokens()->revoke($id)`; it has no
command for it. PHP also records `last_used_at`, at most once a minute (`AuthenticateToken.php:42-44`);
nothing in the API shows it and an app need not.

### What each caller reads

A type is public or private (`public` in its declaration). An account has one role (a name and a list
of capabilities), `grants` and `denials`.

| Caller | Public type | Private type | Internal fields |
| --- | --- | --- | --- |
| nobody | read | 401 | never |
| any token | read | read | where `edit` is held |

Any valid token reads every type, a token with no capability on an account with none included
(`EntryPolicy.php:28-31`). **No read route answers 403**: capabilities decide only internal fields.

The internal fields of a type are seen when the token's account, through the token, holds `edit` of
that type (`EntryPolicy.php:33-36`). With `own` = `edit_<plural>` and `every` = `edit_entries`, all of
(`User.php:69-80`):

1. neither `own` nor `every` is in the account's `denials`; and
2. the token's capabilities hold `*`, `own` or `every`; and
3. the role holds `*`, `own` or `every`, or `grants` holds `own` or `every`.

So: a denial of either form beats everything, `*` included. 2 and 3 need not match on the same name
(a token with `edit_entries` on an account with only `edit_articles` sees articles' internals). `*` in
`grants` or `denials` means nothing. No other verb counts (`publish_*`, `edit_others_*`,
`edit_published_*`, `delete_*`). A name no declared type derives is stored and gives nothing. Role,
grants and denials are read on every request, so a change applies to the next one.

Internal fields, for a caller who may not see them: the key is absent from every payload (not null),
absent from the type description, and a sort by it is the 422 an unknown key gets, with a message that
differs from the unknown key's only in the name (`ContentStore.php:1926-1938`). For a caller who may,
it is an ordinary field, null included.

The built-in roles are `administrator` (`*`) and `editor` (every verb on all entries, globals, terms
and media); a site adds its own.

### Nobody and what is not public

- `GET /types` lists nobody only the public types; a token is listed all of them.
- `/types/{type}`, `/entries/{type}` and `/entries/{type}/{id}` of a private type are 401 to nobody
  (`ApiController.php:130-133`, `ContentStore.php:1627-1636`). The id is not looked at first: an id
  that is there, one that is not and one not written in the locale are all 401.
- A handle no type has is 404 to nobody too, so nobody can tell a private type from none. That is
  PHP's behaviour, kept.
- `sort` is never judged before the 401, so it says nothing about a private type's fields.
- Where nobody sends a private type a bad `page`, `perPage` or `locale`, 401 or 422 is unspecified
  (PHP: 422).

### The 401

`{"message": "..."}` and `WWW-Authenticate: Bearer`, exactly that value, no realm and no `error`
parameter, for both kinds (nobody refused, and a bad token). No other status carries the header.

### Minting a token

`mainstay:token <email> <name> [--capability=<name>]...` (`TokenCommand.php`), run on the server. It
asks for no password.

- The email is lowercased before the account is looked up.
- No `--capability` is a token with none, which still reads. Repeats are dropped; a list holding `*` is
  stored as `["*"]`. The name is trimmed.
- Success: exit 0, the secret alone on the last non-empty line of standard output. PHP prints a
  heading before it. It is never shown again.
- Failure: a non-zero exit, no token stored and no secret printed, for an email with no account; a
  name that is missing, blank or over 255 characters; a capability no declared type derives (the empty
  string too); and a capability the account cannot hand out (`Capabilities.php:133-157`).
- Derived names: `edit`, `edit_published`, `edit_others`, `publish`, `delete`, `delete_others` of each
  `<plural>` and of `entries`; `edit_globals`, `publish_globals`, `manage_terms`, `upload_media`,
  `edit_others_media`, `manage_users`, `manage_settings`; and `*`. PHP adds what its globals,
  taxonomies, plugins and settings derive, none of which the fixture has.
- What an account can hand out:
  - `*`: only where its **role** holds `*` and it has no denial at all.
  - `<verb>_<plural>`: where it holds that or `<verb>_entries` (rules 1 and 3 above).
  - `<verb>_entries`: where it holds `<verb>_entries` itself, and no type's `<verb>_<plural>` is denied.
  - a name of no type: where it holds it.

This bounds only minting. A stored token may hold more than its account now does (the role changed
since), and rules 1 to 3 then take the smaller.

## Refusals

Every refusal is `{"message": "<text>"}` and nothing else, `Content-Type: application/json`
(`ApiController.php:126-143`). PHP with `app.debug` on adds the exception and its trace to the
framework's own 400 and 404, which is not copied. Message wording is not part of the contract; it is
non-empty.

| Status | When |
| --- | --- |
| 401 | a Bearer token that is not stored, on any API route; nobody on a private type ("Access") |
| 404 | `/types/{type}` or `/entries/{type}...` for a handle no type has (`Operations.php:155-164`) |
| 404 | a `{type}` holding a NUL byte (`%00`, `a%00b`) is a handle no type has, the same refusal and a worded message (`Operations.php:155-164`) |
| 400 | a path segment that is not valid UTF-8 (`%ff`, `a%ffb`, `%c3`), whichever route: refused before routing by Laravel's `ValidatePathEncoding` (`Http/Middleware/ValidatePathEncoding.php:20-29`). The message is the framework's (`Malformed URL.`) and the suite does not look at it |
| 404 | `/entries/{type}/{id}` where the type has no entry with that id in the locale read, including an id that belongs to another type (`Operations.php:81-86`) |
| 404 | `{id}` is not `[0-9]+`: `abc`, `-1`, `1.5`, `1e2`, `+101` never match the route (`routes/api.php:27`). The message here is the router's and the suite does not look at it |
| 422 | `page`, `perPage` or `sort` malformed or out of range, as above (`Operations.php:65-71`, `ApiController.php:183`, `ContentStore.php`) |
| 422 | `locale` that is not a content locale, on either `/entries` route (`ContentStore.php:1610-1623`) |

One fault at a time: where a request has several (an unknown type and `perPage=0`), which status
wins is unspecified. PHP's own order is parse whole numbers, then the `perPage` cap, then `page`,
then the type lookup, then `perPage` below 1, the locale and sorting, then the entry
(`Operations.php:65-73`, `ContentStore.php:142-153`).

There is no 403 on any read route ("Access").

## PHP behaviour not copied

1. `content` in every PHP payload and type description (`Entry.php:42-43`): PHP's entry carries a
   rich-text `content` field. Slice 1 has none, so an app must not emit it. The suite's
   `MAINSTAY_IGNORE_KEYS=content` strips it so the PHP app can be the reference.
2. `required` on a PHP `Boolean` is "must be true on write" (`Boolean.php:46-54`, rule `accepted`),
   separately from the property's nullability. Here `required` is only about reads: never null.
3. With the site plugin and its public pages on, PHP answers the 404 for a bad id from the plugin's
   catch-all with `{"message":""}` (`packages/site/src/RenderController.php:28`, `34`); the suite
   does not look at that message.
4. `FILTER_VALIDATE_INT` leniency (`+1`, ` 1`) for `page` and `perPage`.
5. `sort` given as an array (`sort[]=a`) is a 500 in PHP (`ApiController.php:49`); unspecified.
6. Which of several faults is reported first, as above.
7. A very large id (past `PHP_INT_MAX`) is a PHP type error; unspecified.
8. `GET /entries/{type}` reads `where` and `depth`; apps need not.
9. PHP's `input.title` is the class name; here it is the handle in StudlyCase, which is the same
    for every type PHP names after its handle.
10. `locale` given as an array (`locale[]=nl`) is a 500 in PHP (`ApiController.php:52`); unspecified.
11. `locale` that is not valid UTF-8 (`%ff`) is a 500 in PHP, as `sort=%ff` is: the refusal repeats
    the value and cannot be encoded as JSON. A bug rather than a rule; unspecified.
12. A parameter given twice (`locale=nl&locale=en`): PHP takes the last; unspecified.
13. Which characters are trimmed from `locale` beyond ASCII whitespace and the two spaces `sort` is
    tested with: PHP also strips NUL and some invisible characters; unspecified.
14. The app's own locale as the default: PHP follows `App::getLocale()`, so a host whose middleware
    sets it reads in that language, and one that is no content locale is a 422 with no `locale`
    sent. Here the default is the first content locale.
15. Where each locale is served (`mainstay.locales` bases) shows only in `uri`, which is null here.
16. Laravel's `bearerToken()` finds `Bearer ` anywhere in the header, takes what follows the last one
    and cuts it at the first comma: `Basic x, Bearer <secret>`, `xBearer <secret>` and
    `Bearer <secret>,junk` all authenticate. Such headers are unspecified; an app should not copy it.
17. `Bearer` followed by nothing, by a tab, or a secret padded with extra spaces: what PHP does depends
    on whether its web server strips trailing space. Unspecified, except that none may read more than
    nobody unless the secret is a stored one.
18. On MySQL, PHP's `mainstay:token` finds an account by an email spelled with other accents
    (`ádmin@example.test` mints for `admin@example.test`). An app must refuse it.
18. Two `Authorization` headers: unspecified.
19. `OPTIONS` is answered 200 by the framework without looking at the token; CORS is unspecified.
20. `where` and `depth` of a private type are judged partly before the 401 (not-JSON `where` and a
    `depth` too deep are 422 to nobody). Neither is in the contract.
