# Content model, slices 1, 2b, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15 and 16

The language-neutral model of what every Mainstay app serves: entries with
scalar fields only (slice 1), in more than one content locale (slice 2b, "Locales"), to nobody or to
an API token (slice 3, "Access"), filtered by `where` (slice 4, "Where"), created over the API
(slice 5, "Create"), updated, translated and trashed over it (slice 6, "Update", "Delete"),
globals, read and written (slice 7, "Globals"), and relation fields between entries, read to a
`depth` (slice 8, "Relations"), taxonomies, their terms and the terms fields that hold them
(slice 9, "Taxonomies"), rich text fields and every entry's implicit `content` (slice 10, "Rich
text"), drafts, saved, read, published and discarded (slice 11, "Drafts"), and paths: the route a type
declares, the path each entry answers to in each locale and `GET /path` (slice 12, "Paths"), and media:
image and file fields, read with the copies of an image and served by the media route (slice 13, "Media"), and
blocks: the site blocks a type names, held in its content with their data as fields of their own (slice 14, "Blocks"), and
`GET /schema`, the JSON Schema of every payload a caller may be handed (slice 15, "Schema"), and the MCP
endpoint, the same operations as tools over JSON-RPC (slice 16, "MCP").
Read off the PHP package (`packages/cms/src`) and, for paths, its site plugin (`packages/site/src`, cited
`site/`), and for MCP its MCP plugin (`packages/mcp/src`); citations are `file:line` there.
Accounts, signing in to the admin, sessions, the form token and mailed links are `identity.md`'s (slice 17).
Out of scope and so unspecified: restoring and deleting for good, revisions, admin screens,
uploading and managing media, and what "Paths", "Media" and "Blocks" name admin-only or Blade
rendering (the front page, public pages, redirects, `<picture>`, a block's view). An app may ignore a query parameter it does not know; the suite sends none.

## Routes

All under the API prefix (`api/mainstay` in PHP, `MAINSTAY_API_PREFIX`, `config/mainstay.php`).
Every response is JSON with `Content-Type: application/json`, except a `204`, which has no
body. Requests send `Accept: application/json`.

| Route | Answer |
| --- | --- |
| `GET /` | `{"name":"mainstay","version":"<non-empty string>"}` (`routes/api.php:15-18`) |
| `GET /types` | `{"data":[description, ...]}`, the types the caller may read, in declaration order (`ApiController.php:32-35`, `Operations.php:44-47`) |
| `GET /types/{type}` | one description, not wrapped (`Operations.php:49-55`) |
| `GET /schema` | the JSON Schema 2020-12 of every payload the caller may be handed, not wrapped; see "Schema" |
| `GET /entries/{type}` | `{"data":[payload, ...],"meta":{...}}` |
| `GET /entries/{type}/{id}` | one payload, not wrapped |
| `GET /path?uri=&locale=&depth=` | the payload of the entry at a path, not wrapped; see "Paths" |
| `POST /entries/{type}` | `201`, the payload of the entry created, not wrapped; see "Create" |
| `PATCH /entries/{type}/{id}` | `200`, the payload of the entry updated, not wrapped; see "Update" |
| `DELETE /entries/{type}/{id}` | `204` and no body, the one answer that is not JSON; see "Delete" |
| `GET /globals/{type}` | the global's payload in one locale, not wrapped; see "Globals" |
| `PUT /globals/{type}` | `200`, the payload of the global written, not wrapped; see "Globals" |
| `POST /drafts` | `200`, a draft saved, or `204` and no body; see "Drafts" |
| `GET /drafts/{id}`, `GET /drafts?type=&entry=` | a draft, not wrapped; see "Drafts" |
| `POST /drafts/{id}/publish` | `200`, the payload of what the draft put live, not wrapped; see "Drafts" |
| `DELETE /drafts/{id}` | `204` and no body; see "Drafts" |
| `POST /mcp` | the MCP endpoint, JSON-RPC 2.0: `200` and one JSON object, or `202` and no body; see "MCP" |

Outside the prefix, the media route serves the files of images and documents, not JSON: `GET /media/{file}` and
`GET /media/s/{file}?expires=&signature=` in PHP, at the root of the host ("Media", "The media route").

Every route but the draft routes reads and writes **what is live**: no read, listing, `where`, `sort`,
total or embedded entry answers anything of a draft, and an entry not published yet is in none of them
("Drafts", "What else sees a draft: nothing").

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
- `route` (optional): the pattern its entries' paths are built from, one for every locale or one per
  locale, see "Paths", "Declaring a route" (PHP's `#[Route]` on the class).
- `blocks` (optional, an entry type's): the site blocks its content holds at its top level, see "Blocks",
  "Declaring blocks" (PHP's `#[Blocks]` on the class).
- `fields`: a list of `{name, type, required}` (plus `options` for `select`, and `localized: true`
  for a field that differs between locales, `Field.php:88`). Any field type may be localized, and any
  declared field may be `internal: true` (PHP's `#[Internal]`, `Field.php:99`, `123-132`), see "Access".
  A field may also declare what a create holds it to, see "Create":
  - `max` on `text`: the most characters it holds, a whole number from 1 to 255, 255 where not
    declared (PHP's `#[Text(max: 8)]`, `Text.php:31`, `43-53`, which also sizes its column);
  - `min` and `max` on `integer` and `number`: inclusive bounds, whole numbers on an `integer`
    (PHP's `#[Number(min: 1, max: 10)]`, `Number.php:20-21`, `56-62`, `78-83`);
  - `default`: the value a create stores where the field is left out, one the field takes (PHP's
    property default, `public float $weight = 1.5`, `Field.php:100-101`, `ContentStore.php:2160-2172`),
    and, for a localized field, what a translation added by an update stores ("Update").

  An `image` field declares its `sizes` and a `file` field the extensions it takes, `accept` ("Media",
  "Declaring an image or a file field").

Every entry type also has two implicit fields, which a declaration does not list: `title`, `text`,
required and localized (`Entry.php:30-31`), and `content`, `richText`, optional and localized
(`Entry.php:42-43`, "Rich text", "The implicit content"). A type is an entry type, `shape` `"entry"`, unless it is declared a
global, `"global"`, which differs as "Globals", "Declaring a global" says, or a taxonomy, `"taxonomy"`, an
entry type whose entries are terms ("Taxonomies").

A field `name` is camelCase `[a-z][A-Za-z0-9]*`, in Rust and Go at most 63 characters once
snake_cased. Names are unique within a type and may not be
reserved. Reserved (`ContentSchema.php:84-88`, `Schema.php:46-50`, `Payload.php:26-40`), compared after
snake_casing the name: `id`, `type`, `locale`, `uri`, `created_at`, `updated_at`, `deleted_at`,
`site_id`, `parent_id`, `owner_id`, `published_by`, `template`, `missing`; and `title` and `content`
(implicit), on a global too.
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
| `text` | string, at most `max` characters (255) | `{"type":"string","maxLength":<max>}` | `Text.php:51-54` |
| `textarea` | string, unbounded, may hold newlines | `{"type":"string"}` | `Textarea.php:37-40` |
| `integer` | whole number | `{"type":"integer"}`, with `minimum`/`maximum` where declared | `Number.php:77-83` over `int` |
| `number` | any finite number | `{"type":"number"}`, with `minimum`/`maximum` where declared | `Number.php:77-83` over `float` |
| `boolean` | `true`/`false` | `{"type":"boolean"}` | `Boolean.php` |
| `date` | `YYYY-MM-DD` | `{"type":"string","format":"date"}` | `Date.php` |
| `moment` | RFC 3339 UTC, `YYYY-MM-DDTHH:MM:SSZ` | `{"type":"string","format":"date-time"}` | `Date.php:174-177` |
| `select` | one of the field's `options`, a string | `{"type":"string","enum":[...options]}` | `Select.php` |
| `relation` | a reference or an embedded payload, one or a list; see "Relations" | see "Relations", "Declaring a relation" | `Relation.php` |
| `terms` | a list of term ids or embedded terms; see "Taxonomies" | `{"type":"array","items":{"type":"integer"}}` | `Terms.php` |
| `richText` | a document, a JSON object; see "Rich text" | `{"type":"object","properties":{"type":{"const":"doc"},"content":{"type":"array"}},"required":["type","content"]}` | `RichText.php` |
| `image` | written as an image's id; read as the image with its copies, or the id where it is missing; see "Media" | `{"type":["integer","null"]}`, required or not | `Image.php` |
| `file` | written as a document's id; read as the document, or the id where it is missing; see "Media" | `{"type":["integer","null"]}`, required or not | `File.php` |

Why this set: each is a single column holding a JSON scalar, needs nothing else to read (no
rows of its own, no loaded neighbour, no stored tree), and orders totally, so every one can be
sorted on. `Number` is two types here because PHP picks integer or float from the property's
PHP type (`Number.php:77-83`), which a declaration in another language needs said outright.
`select` is included because a closed list of strings is as scalar as text. `relation` (slice 8)
is the one exception: it points at other entries, which a read loads, and its lists and references to
several types are kept as JSON, so it sorts on nothing and only a relation to one entry of one type is
filtered on ("Relations"). `terms` (slice 9) is a list relation to one taxonomy kept in rows of its own,
which `where` asks which entries hold a term and which sorts on nothing ("Taxonomies"). `richText`
(slice 10) is a tree kept as JSON, neither filtered nor sorted on ("Rich text"). `image` and `file`
(slice 13) each keep one media item's id in a column, read as the item, which a read loads; `where` takes
the id as it takes a relation's, and they sort on nothing ("Media"). Blocks are no field type: a type's
blocks are held in its `content` ("Blocks").
PHP's JSON-kept fields
cannot be sorted either way (`ContentStore.php:1946-1948`).

How long a textarea a create takes is under "Create". PHP's own column is a `TEXT`, at most 65535 bytes
on MySQL; the Rust and Go apps' is a `LONGTEXT` there.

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

`routed` is whether the type declares a route ("Paths") and `public` whether it is public, the same for
every caller (`Operations.php:166-182`). `input` is the JSON
Schema of the payload's fields (`Mainstay.php:493-514`): `properties` has `title`, `content` (an entry
type's, "Rich text") and every declared field the caller may see (an internal one is in neither `properties` nor `required` for
anyone else), with the fragment above; an optional field's `type` becomes `[type, "null"]` and
a `select`'s `enum` gains `null` (`Field.php:321-341`). `required` lists every property
name, optional ones too, in any order, since JSON Schema asks for the key, not for a value
(`Mainstay.php:504-512`). `title` is the handle in StudlyCase (`BlogPost`). No description names a type the
caller may not read, anywhere in it: a reference to several types one of which is private is described to nobody
as "Relations", "Declaring a relation" says. What a read hands out, with what the fields point at
loaded, is `GET /schema`'s ("Schema").

## The entry payload

Keys, in this order, then the fields in declaration order with `title` and `content` first
(`Payload.php:24-40`):

```json
{"id":101,"type":"article","locale":"en","uri":null,"createdAt":"2026-01-01T09:00:00Z","updatedAt":"2026-01-05T12:00:00Z","title":"Alpha","content":null,"slug":"maple", ...}
```

- `id`: integer, unique within a type, not across types.
- `type`: the handle.
- `locale`: the locale read, `en` or `nl`, see "Locales" (`Payload.php:30`).
- `uri`: the entry's path in the locale read, a string beginning `/`, where its type declares a route;
  `null` where it does not, as for every type the seed holds entries of ("Paths", "Reading uri";
  `Payload.php:31`, `ContentStore.php:1574-1585`).
- `createdAt`, `updatedAt`: moments, never null for a stored entry (`Payload.php:34-38`).
- Every field is present, null where optional and unset; none is ever left out, except an internal
  field from a caller who may not see it, whose key is absent (`ContentStore.php:2520`). An image or file
  field holds the item as "Media", "Reading an image" and "Reading a file" say, or its id where it is
  missing, or restricted and the caller holds no token ("Media", "Access").

JSON key order is not part of the contract, with one exception: `input.properties` in a type
description ("The type description") begins with `title`, then `content` where the type has one ("Rich
text", "The implicit content"), before every declared field. A key not listed here is a failure: the
suite compares payloads whole.

## Locales

The content locales are `en`, the default, and `nl` (`mainstay.locales`, `config/mainstay.php:63`,
`Mainstay.php:701`; the first is the default). `?locale=` picks the one both `/entries` routes and
`GET /path` read (`ApiController.php:52`, `59`, `71`). Where each is served, which only a path's checks
see, is under "Paths", "Where each locale is served".

- Absent or empty is `en`. PHP's own default is the application's locale, `App::getLocale()`
  (`ContentStore.php:1610-1623`), which the reference app sets to `en`; no request header changes it,
  `Accept-Language` included.
- The value is trimmed first, as `sort` is (`TrimStrings`, then `ConvertEmptyStringsToNull`,
  `Foundation/Configuration/Middleware.php:523-524`), so `%20nl%20` and `%C2%A0nl` are `nl` and `%20`
  alone is `en`. NUL goes with the whitespace, as it does from a body's `locale` ("Update", "The
  body"): `%00nl%00` is `nl`, while one inside (`n%00l`) is refused. (PHP's `Str::trim` leaves NUL;
  unspecified there, and the Rust and Go apps strip it.)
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

`GET /entries/{type}?where=&sort=&page=&perPage=&locale=`

`where` is under "Where" below.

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
  type, `uri`, `type`, `locale`, a lone `-` (`ContentStore.php:1936-1938`), a relation field
  ("Relations", "Where and sort"), a rich text field, `content` included ("Rich text"), an image or file
  field ("Media", "Where and sort"), and a key named twice in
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

### Where

`where` narrows a listing to the entries that meet conditions on their fields and stamps
(`ApiController.php:41-48`, `158-171`; `ContentStore.php:1684-1686`, `1770-1814`, `1869-1891`,
`1926-1996`). Example, URL-encoded in a real request:

```
where={"status":"live","views":{">":10,"<":40},"rating":{"in":[1.5,null]}}
```

**The value.** After URL decoding, a JSON text (RFC 8259). Its ends are stripped as `sort`'s are;
absent, empty or only whitespace is no condition. Otherwise it is a JSON object, `{}` included
(no condition), or a 422: invalid JSON (a lone surrogate escape `"\ud800"` included), a string, a
number, `true`, `null`, an array, `[]` included. A member name repeated in one object is
unspecified. Each member names a key and its condition; an entry is
listed only if it meets **every** condition of **every** key (AND). There is no OR across keys.

**Keys** are what `sort` takes, without `-`: a field the caller may see (`title` included), `id`,
`createdAt`, `updatedAt`, spelled exactly (`ContentStore.php:1926-1951`), a relation to one entry
of one type, which `sort` does not take, as "Relations", "Where and sort" says, and a terms field, which
`sort` does not take either and which takes only `=` and `in`, as "Taxonomies", "Where on terms" says, and an image
or file field, which takes an item's id as a relation to one does ("Media", "Where and sort"). Anything else is a 422: a
name no field has, another case (`Title`), snake case (`published_at`), another type's field,
`type`, `locale`, `uri`, a rich text field, `content` included ("Rich text", "Where and sort"), and an
internal field the caller may not see ("Access").

**Conditions.** A condition is one of:

- a value: `{"status":"live"}` is shorthand for `{"status":{"=":"live"}}`;
- an object of one or more operators, each with its operand, all of which must hold:
  `{"views":{">":10,"<":40}}` is `10 < views < 40`.

| Operator | Operand | Matches an entry whose value |
| --- | --- | --- |
| `=` | one value | equals it |
| `!=` | one value | is not null and does not equal it |
| `<` `<=` `>` `>=` | one value, not null | is not null and compares so with it |
| `in` | JSON array of values | equals one of them |
| `not_in` | JSON array of values | is not null and equals none of them |

Operator names are exact: `IN`, `==`, `<>`, `like`, `eq` and `""` are 422s
(`ContentStore.php:67`, `1787-1789`). Also a 422 (`ContentStore.php:1776-1778`, `1885-1891`):

- a JSON array as the condition (`{"views":[20]}`, `{"views":[]}`): write `{"in":[...]}`;
- an empty object as the condition (`{"views":{}}`);
- an array or object where one value belongs: the operand of `=`, `!=` or an ordering operator, or an
  element of `in`'s or `not_in`'s list (`{"views":{"=":[20]}}`, `{"views":{"in":[[20]]}}`).

**Values.** A value has the JSON type of its key, or it is a 422 (PHP is more lenient, see "PHP
behaviour not copied"):

| Key | Value |
| --- | --- |
| `integer` field, `id` | a JSON number with a whole value (`20`, `20.0`, `2e1`) |
| `number` field | any JSON number |
| `boolean` field | `true` or `false` |
| `text`, `textarea`, `select` field, `title` | a string |
| `date` field | a string, `YYYY-MM-DD` or an RFC 3339 date-time |
| `moment` field, `createdAt`, `updatedAt` | a string, `YYYY-MM-DD` or an RFC 3339 date-time |

and `null` wherever a value goes, under "Null" below. Unspecified: on an `integer` field a whole number
outside the signed 32-bit range, which is what PHP's column holds (`Number.php:50-53`, Laravel's
`integer`); on `id` one outside the signed 64-bit range; on an `integer` field or `id` one past ±2^53
written with a point or an exponent; and anywhere a number that is no finite double (`1e400`).

Whether a number on an `integer` field or `id` is whole is judged on the value as written, not on the
double nearest it, for every operator and inside `in` and `not_in`: `20.0`, `2e1`, `200e-1`, `-0.0`
and `0e0` are whole, while `20.0000000000000000001` and `1e-400` are 422s.

A string value that is not blank ("Null" below) and holds a NUL character is a 422.

**Limits.** The Rust and Go apps refuse with a 422:

- a `where` longer than 16384 bytes, counted after URL decoding and stripping its ends;
- more than 100 conditions, a condition being one operator on one key (`{"views":{">":1,"<":9}}` is
  two, an `in` list one);
- more than 1000 values in total: the elements of every list and every single value, nulls included.

**Dates and moments.** Two forms only:

- `YYYY-MM-DD`: a real calendar day; `2026-02-30` and `2026-3-5` are 422s.
- RFC 3339 date-time: `YYYY-MM-DDTHH:MM:SS`, optionally `.` and one or more digits, then `Z` or an
  offset `+HH:MM` / `-HH:MM` (hours 00-23). `2026-02-01 08:30:00` (a space, no zone),
  `2026-02-01T08:30:00` (no zone) and `2026-02-01T08:30:00+25:00` are 422s. The suite sends `T` and
  `Z` upper case; lower case, which RFC 3339 permits, is unspecified. So are a year below 1000 (MySQL's
  `DATE` range starts there) and a leap second, `:60`.

What each form means:

- On a `date` field, a day, compared by day. `YYYY-MM-DD` is that day. A date-time is the date it
  is written with: the time and the offset are dropped, never applied, so
  `2026-03-05T23:30:00-05:00` and `2026-03-05T00:30:00+02:00` are both `2026-03-05`
  (`Date.php:136-143`, the day of a parse that keeps its offset).
- On a `moment` field, `createdAt` and `updatedAt`, an instant, compared as instants. A date-time is
  the instant it names, offset applied: `2026-02-01T09:30:00+01:00` is `2026-02-01T08:30:00Z`.
  `YYYY-MM-DD` is midnight UTC that day, `T00:00:00Z`, so `{"publishedAt":{">=":"2026-02-05"}}`
  is every moment on or after that UTC day. Fractional seconds are compared exactly: stored moments
  are whole seconds, so `{"=":"2026-02-01T08:30:00.5Z"}` matches nothing and
  `{"<":"2026-02-01T08:30:00.5Z"}` includes `08:30:00Z`.

**Comparing.** Integers, numbers and `id` numerically, an integer against a number too (`rating = 3`
matches `3` stored as a number). On a `number` field a whole number written without point or exponent
compares exactly with the stored double, for every operator and inside `in` and `not_in`, over the
signed and unsigned 64-bit ranges: with `9007199254740992` stored, `9007199254740993` is greater, not
equal. A number written with a point or exponent is read as the nearest double. A whole number past
64 bits is unspecified, but never a 500. Booleans: `false < true`. Dates by day, moments and stamps by
instant. Text (`title`, `text`, `textarea`, `select`) is compared in the database under its collation,
as it is sorted ("Text order is the database's"), and that holds for `=`, `!=`, `in` and `not_in`
too: whether `"Maple"` equals `"maple"`, `"Eclair"` equals `"Éclair"` or `"maple "` equals `"maple"`
is unspecified (PHP on MySQL: yes to all three; on SQLite and PostgreSQL: no). An identical string is
always equal, and a value is never equal to one the collation holds different. A `select` takes any
string; one that is no option is a string no entry holds.

**Null.** A field that is null meets no comparison with a value: not `=`, not `!=`, not an ordering
operator, not `in`, not `not_in` (`ContentStore.php:1806-1814`). So `{"reviewed":{"!=":true}}`
lists the entries reviewed `false`, not those with no answer, and `{"rating":{"not_in":[1.5]}}`
leaves out the entries with no rating. To ask about null, name it:

- `{"=":null}` is "is null", `{"!=":null}` is "is not null".
- A `null` in `in`'s list adds "or is null"; in `not_in`'s, "and is not null"
  (`ContentStore.php:1869-1883`). So `{"rating":{"in":[1.5,null]}}` is a rating of 1.5 or none.
- `{"in":[]}` matches nothing; `{"not_in":[]}` matches every entry, null ones included.
- `null` with `<`, `<=`, `>` or `>=` is a 422, judged on the value as sent, whatever the field
  (`ContentStore.php:1797-1803`).

A required field is never null, and `null` asks for what a write that left it unset stores, its
empty value (`ContentStore.php:1964-1996`, `Field.php:367-374`): `false` for a boolean, `0` for an
integer or number, `""` for `text`, `textarea` and `title`. So on a required field
`{"featured":null}` lists the entries featured `false`, `{"views":null}` those with 0 views,
`{"views":{"!=":null}}` those with any other number, and `{"featured":{"in":[true,null]}}` all of
them. A required `date`, `moment` or `select` has no empty value, and neither have `id`, `createdAt`
and `updatedAt`: there `null` stays null, which no entry holds (`=` and `in` match nothing by it,
`!=` everything).

A blank string, empty or only space, tab, line feed, carriage return, NUL or vertical tab (PHP's
`trim`), means on a `text`, `textarea` or `select` field what a stored one reads as ("Required and
optional"): `null` where the field is optional, so `{"blurb":""}` lists the entries with no blurb
and `{"blurb":{"<":""}}` is the 422 of an ordering operator against null; and `""` on a required
`text`, `textarea` or `title`, which no entry holds. On a required `select` it is unspecified (PHP:
422).

**With the rest of the listing.** Conditions choose the entries; `sort`, `page` and `perPage` then
apply to those alone. `total` and `lastPage` count only the entries that match, so a `where` nothing
meets is one empty page. `locale` decides which entries there are and which value a localized field
compares: an entry not written in the locale is never listed, and a localized field its translation
leaves unset is null whatever another locale holds.

**Access.** An internal field the caller may not see is refused exactly as a key no field has: the
same 422, with a message that differs only in the name (`ContentStore.php:1935-1938`). A token that
is not stored is a 401 whatever `where` holds, and nobody is answered 401 on a private type before
any key or condition is looked at, so a private type's fields cannot be probed through `where`.
Whether nobody sending a private type a `where` that is not JSON or not an object gets 401 or 422
is unspecified, but it is what a handle no type has gets (PHP: 422 for both, as it parses `where`
before it looks at the type).

**Order of checks.** One fault at a time, as under "Refusals": among several faults in one `where`, or
a `where` fault beside a bad `sort`, which is reported is unspecified. PHP's order: the JSON, the
object, then key by key in the order written (key, list, operator by operator: name, null with an
ordering operator, list, value), then `sort`.

## Access

Who may read, below; who may create, update and delete, under "Create", "Update" and "Delete"; who may
save, read, publish and discard a draft, under "Drafts", "Who may". No draft route is a read: nobody is
refused every one, and a token needs the capabilities a write would. Who is served a media file, which no
token decides, under "Media", "The media route".

### Who the caller is

The one credential is `Authorization: Bearer <secret>` (`AuthenticateToken.php:26-49`). The scheme
name is matched in any letter case and one space follows it. A token is read from nowhere else: not
the query string, not the body, not a cookie.

- No `Authorization` header, or one of another scheme (`Basic ...`, a bare secret): **nobody**. Not a
  401 by itself, so a proxy's basic auth in front of the API does not break public reads.
- `Bearer <secret>` for a stored token: that token's account, limited by the token.
- `Bearer <anything else>`: **401**, never a fall back to nobody, on a public type too
  (`AuthenticateToken.php:36-40`). Unknown, mistyped, revoked and a secret not starting `mst_` are
  all this one case. So is the scheme alone, `Bearer` with nothing after it (`Bearer ` reaches an app
  without its trailing space): an empty secret, which no token has. PHP answers nobody to it; the
  Rust and Go apps fail closed (each app's own tests check it, the suite does not).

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
and media); a site adds its own. A taxonomy's internal fields are seen through `manage`, not `edit`
("Taxonomies", "Who may write terms").

### Nobody and what is not public

- `GET /types` lists nobody only the public types; a token is listed all of them.
- `/types/{type}`, `/entries/{type}` and `/entries/{type}/{id}` of a private type are 401 to nobody
  (`ApiController.php:130-133`, `Operations.php`, `type()`). The id is not looked at first: an id
  that is there, one that is not and one not written in the locale are all 401.
- **Nobody cannot tell a private type from none.** On every route that names a type, in its path
  (`/types/{type}`, `/entries/{type}`, `/entries/{type}/{id}`, `/globals/{type}`, every method) or in its
  query or body (`GET /drafts?type=`, `POST /drafts`), and in every MCP tool taking a `type` ("MCP"), a handle
  that names no type nobody reads is answered to nobody with the 401 of "The 401": a private type of any
  shape, a handle no type has (`nope`, one holding a NUL byte), and in a draft's save no type at all. It is
  the same answer for each of them, status, body and headers alike, whatever else the request holds: nothing
  that depends on the type (its shape, its fields, its entries, `sort`, a `where` key, the body's `data`) is
  judged before it, and what is judged before it (a token that is not stored, `where` as JSON, a whole
  number, `perPage`'s cap, `page`, a body too deep to read) is judged without looking at the type.
- A handle that names a public type of another shape than the route's (`/globals/article`,
  `/entries/banner`) is the 404 of a handle no type has, to nobody too: `GET /types` lists it to nobody, so
  the 404 tells nobody nothing. A token reads every type and `GET /types` lists it every handle, so to a
  token a handle no type has is the 404 it always was, and a type it may not write keeps its 403: neither
  says which handles exist.
- `sort` is never judged before the 401, so it says nothing about a private type's fields.
- `GET /path` answers nobody no 401: a private type's entry is the 404 of nothing there ("Paths", "GET /path").
- Where nobody sends a private type a bad `page`, `perPage` or `locale`, 401 or 422 is unspecified, but
  it is what the same request naming a handle no type has is answered (PHP: 422 for `page` and `perPage`
  over the cap, judged before the type; 401 for `perPage` below 1 and for `locale`).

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
  entry type's `<plural>` and of `entries`; `edit` and `publish` of each global's `<handle>` (`edit_banner`;
  never a plural) and of `globals`; `manage` of each taxonomy's `<plural>` (`manage_tags`) and
  `manage_terms`; `upload_media`, `edit_others_media`, `manage_users`, `manage_settings`; and `*`. PHP
  adds what its plugins and settings derive, none of which the fixture has. A taxonomy's names are
  handed out as an entry type's are, with `manage_terms` as its all-types form. A global's names are handed
  out as an entry type's are, `<verb>_<handle>` and `<verb>_globals` in place of `<verb>_<plural>` and
  `<verb>_entries`.
- What an account can hand out:
  - `*`: only where its **role** holds `*` and it has no denial at all.
  - `<verb>_<plural>`: where it holds that or `<verb>_entries` (rules 1 and 3 above).
  - `<verb>_entries`: where it holds `<verb>_entries` itself, and no type's `<verb>_<plural>` is denied.
  - a name of no type: where it holds it.

This bounds only minting. A stored token may hold more than its account now does (the role changed
since), and rules 1 to 3 then take the smaller.

## Create

`POST /entries/{type}` writes a new entry in one locale, live at once, and answers it; an entry that is
not to be live yet starts as a draft instead ("Drafts")
(`routes/api.php:26`, `ApiController.php:67-70`, `Operations.php:95-98`, `ContentStore.php:212-226`).

```
POST /api/mainstay/entries/sample
Authorization: Bearer mst_...
Content-Type: application/json

{"data":{"title":"Hello","code":"h1","quantity":2},"locale":"nl"}
```

### The body

- JSON (RFC 8259) sent as `Content-Type: application/json`; parameters such as `; charset=utf-8` are
  allowed. Any other content type, or none, is a 422 even when the bytes are JSON.
- A JSON object with `data`, an object keyed by field name, and optionally `locale`. Other members are
  ignored.
- A 422: a body that is not JSON (empty, malformed, a lone surrogate escape `"\ud800"`), that is not
  an object (an array, a string, a number, `null`), that has no `data`, or whose `data` is not an
  object (a string, a number, `null`, a list, `[]` included). Whether that 422 carries `errors` is
  unspecified (PHP: none, but `[]` reads as `{}`, so `"data":[]` is answered as an empty object is).
- A member named twice is unspecified.
- So is what a body nesting arrays and objects more than 500 deep is answered, but never a 500: PHP
  reads none past 512 and Go none past 10000, each refusing it whole.
- Size: every app takes a body of up to 1 MiB, 1048576 bytes. The Rust and Go apps refuse a longer one
  with 413 `{"message"}` and write nothing. The suite sends exactly 1 MiB, which must be written, and
  9 MiB, which must not be (it asserts only that, and that the answer is not 201).
- `locale` is read as `?locale=` is ("Locales"): trimmed; absent, `null` or empty is the default
  locale; otherwise exactly a content locale, or a 422 (`de`, `NL`, `nl-NL`, `*`). A `locale` that is
  not a string (`5`, `true`, `false`, a list, an object) is a 422.
- Only the body counts. A `data` or `locale` in the query string of a create is unspecified, and the
  suite sends none.

### Who may create

Nobody: 401, `WWW-Authenticate: Bearer`, on a public type as on a private one
(`Policies/EntryPolicy.php:22-24`, `Capabilities.php:108-112`). A token: its account, through the
token, must hold both `edit` and `publish` of the type (`Policies/EntryPolicy.php:38-56`;
`ContentStore.php:216-219`, `1655-1677`), each judged by rules
1 to 3 under "What each caller reads", with `own` = `<verb>_<plural>` and `every` = `<verb>_entries`:
a denial of either form, a token without `*` or either form, a role and grants without them. The
two verbs are judged apart, so a token holding `edit_entries` on an account holding `*` is refused for
want of `publish`. Otherwise 403 `{"message"}`, with no `WWW-Authenticate`. A term, an entry of a
taxonomy, needs `manage` of it instead ("Taxonomies", "Who may write terms").

`edit` of the type is what shows its internal fields, so every caller who may create sees them: on a
create they are ordinary fields, written and answered like the rest.

The entry's **owner** is the account of the token that created it (`ContentStore.php:222`, PHP's
`owner_id`), which "Update" and "Delete" ask about. Nothing in a payload shows it.

### The data

**Keys.** Exactly the names of the type's fields, `title` included, spelled as declared. Any other key
is a 422 `{"message"}` with no `errors`: a name no field has, another case (`Title`), snake case
(`created_at`), another type's field, `id`, `type`, `locale`, `uri`, `createdAt`, `updatedAt`,
`template` (`ContentStore.php:2137-2139`). `content` is a field of every entry type ("Rich text"). Keys are judged before values: with an unknown
key present, no value is reported.

**Strings.** Every string in the body, `locale` and every string in `data`, is first stripped at both
ends of what PHP's `trim` strips, space, tab, line feed, carriage return, NUL and vertical tab, and of
other whitespace, and an empty string is then `null` (Laravel's `TrimStrings` and
`ConvertEmptyStringsToNull`, which PHP applies to a JSON body as to a query). So `"  Hello\t"` is
stored as `Hello`, `"a\u0000"` as `a`, `"   "` is null, and whitespace inside a string is kept. The
suite strips space, tab, line feed, carriage return and NUL; which characters beyond PHP's `trim` go is
unspecified (PHP's `Str::trim` also strips Unicode spaces such as U+00A0). A string inside a document is
never stripped ("Rich text", "Writing a document").

**Each field** (`ContentStore.php:2129-2286`, the field's `rules()`):

| Given | Optional field | Required field |
| --- | --- | --- |
| left out | its `default`, or null | its `default`; else `false` for a boolean; else a 422 |
| `null`, or a blank string | null, even with a `default` | `false` for a boolean; else a 422 |
| a value | checked as below | checked as below |

A required boolean is never "missing": it is `false` unless `true` is sent (`Boolean.php:46-54`, a
checkbox has no unanswered state). A value is of the field's JSON type and meets its constraints, or
the field is a 422:

| `type` | Takes |
| --- | --- |
| `text` | a string of at most `max` characters, counted as Unicode code points after stripping (`😀` is one) |
| `textarea` | a string. Every app takes up to 65535 bytes of UTF-8 on every database. A longer one is stored whole or refused with 422, never cut short and never a 500: the Rust and Go apps store it whole, as far as the body's 1 MiB goes; PHP does not hold to this on MySQL ("PHP behaviour not copied", 46) |
| `integer` | a JSON number whose value as written is whole: `5`, `5.0`, `5e0`, `50e-1`, `-0.0` are 5 and 0; `5.5`, `5.0000000000000000001` and `1e-400` are 422s. Within the signed 32-bit range, `-2147483648` to `2147483647`, which PHP's column holds; outside it a 422. Within `min` and `max` |
| `number` | a JSON number that is a finite double (`1e400` is a 422), within `min` and `max`. Stored and answered as the nearest double: a whole number written without point or exponent that no double holds exactly, `9007199254740993`, is stored as `9007199254740992` (round half to even), not refused |
| `boolean` | `true` or `false` |
| `date` | `YYYY-MM-DD` or an RFC 3339 date-time, as under "Where", "Dates and moments": a real calendar day; a date-time is the date it is written with, its time and offset dropped |
| `moment` | the same two forms: a date-time is the instant it names, stored in UTC to the second, a fraction cut off (`08:30:00.999Z` is `08:30:00Z`); `YYYY-MM-DD` is midnight UTC that day. The last moment is `9999-12-31T23:59:59Z`, judged once the offset is applied and the fraction cut: `9999-12-31T23:59:59.9Z` is that moment, not past it, and a later instant is a 422. See "The ends of time" below |
| `select` | one of `options`, exactly (`S` is not `s`) |
| `relation` | references to targets that are there, as "Relations", "Writing a relation" says, which also gives what left out, `null` and blank hold |
| `terms` | a list of ids of terms that are there, each once, as "Taxonomies", "Writing a terms field" says, which also gives what left out, `null`, blank and `[]` hold. A write never creates a term |
| `richText` | a document within the closed schema, stored and answered as written, as "Rich text", "Writing a document" says. No default |
| `image`, `file` | the id of an item in the library, out of the trash and of a kind the field takes, as "Media", "Writing an image or a file" says, which also gives what left out, `null` and blank hold. No default |

**The ends of time.** What an instant after `9999-12-30T22:00:00Z`, up to and including
`9999-12-31T23:59:59Z`, is answered is unspecified, but never a 500: PHP and Go store it, while the
Rust framework's timestamps end at the former and Rust refuses it with 422. A year below 1000 is
unspecified, as written or where only the offset carries the moment there
(`1000-01-01T00:00:00+23:00`).

A value of another JSON type is a 422 whatever it holds: a number or `true` on `text`, a string on
`integer` or `number` (`"5"`), `1` or `"true"` on `boolean`, a number on `date`, a list or an object
anywhere. A string that still holds NUL once stripped (`"a\u0000b"`) is a 422. `min` and `max`
compare the value as the double it is stored as.

A routed type holds the fields its patterns name to more, and its path to rules of its own: "Paths",
"What a path may not be".

**Errors.** A value fault is a 422 `{"message": "...", "errors": {...}}`. `errors` has exactly the
fields at fault as keys, every one of them and no other, each a non-empty list of non-empty strings
(`ApiController.php:136-137`). The wording is not part of the contract; the suite compares keys only.

### The answer

`201`, the entry's payload ("The entry payload"), equal to what `GET /entries/{type}/{id}` with the
same `locale` answers a reader who sees its internal fields:

- `id`: a new positive integer no other entry of the type has. Nothing else about it is specified.
- `createdAt` and `updatedAt`: the same moment, the time of the write by the server's clock, to the
  second.
- `locale`: the locale written. Every field is present, holding what was stored under "The data".
- `uri`: for a routed type, the path built in the locale written ("Paths").

The entry exists in that locale only. In every other locale it is a 404 and is not listed, until an
update adds a translation ("Update").

**Nothing is half-written.** A create refused with any status writes nothing: no entry, no translation
row, in no locale (`ContentStore.php:2367-2416`, one transaction after validation). An app answers 201
only once the entry is stored.

### Order of checks

1. A bearer token that is not stored: 401, as on every route ("Access").
2. The type. Nobody: 401 for a handle that names no type nobody reads, a private type or none, before
   anything else about the request ("Access", "Nobody and what is not public"). A token, and nobody naming
   a public global: 404 for a handle that is no entry type.
3. Nobody: 401. A token without the capabilities: 403. Before any look at the body, so a body that is
   not JSON, an unknown key or a bad value from such a caller is still a 401 or a 403.
4. A body past 1 MiB: 413, from the Rust and Go apps, whatever it holds and whatever it is sent as.
5. The content type, the body, `locale`, the keys, then every value: 422.
6. For a routed type, the path: 422 ("Paths", "What a path may not be").

Where `locale` is bad and the caller is refused at 3, 401/403 or 422 is unspecified (PHP: 422 on a type
nobody reads, as it reads the locale before it authorizes; never on one it does not, refused at 2). Among the 422s of 5, which is reported first is unspecified,
except that an unknown key is reported instead of value faults.

### The fixture types written to

The suite writes only to `sample` (public) and `scrap` (private) of `fixtures/seed.json`, to `link`
("Relations", "The fixture relations"), to `card` and the taxonomy `label` ("Taxonomies", "The
fixture taxonomies"), and to `essay`, `page`, `brief` and `gallery` ("Rich text", "Paths", "Media"), which hold no entries in the seed but one essay, and updates and trashes only entries it created there. It never reads them against
the seed, so what it reads of the other types stays the seed's whatever ran before, and it never
assumes them empty, so it can run twice. Before a run the app's seed command loads the seed afresh,
which empties them. `sample` declares one field of each kind with every constraint above, and a
localized one with a default (`motto`); `scrap` has one optional field, so a key of `sample` is another
type's to it. The role `sample_writer` (`edit_samples`, `edit_published_samples`, `publish_samples`,
`delete_samples`), its account `writer@example.test`, its tokens `writer` (`*`), `writer_edit_only`
(`edit_samples`), `writer_unpublished` (`edit_samples`, `publish_samples`) and `writer_delete_only`
(`delete_samples`), and the admin's token `admin_samples` (`edit_samples`, `edit_published_samples`,
`publish_samples`, `delete_samples`, no `*_others`) are there for "Who may create", "Who may update"
and "Who may delete".

### Left to later slices

`template`; giving an entry to another owner; PHP's `published_by` and revisions. None of them is
specified for a create either. (Blocks are slice 14's, written by a create as `content`: "Blocks".)

## Update

`PATCH /entries/{type}/{id}` changes an entry that is there, in one locale, live at once, and answers
it. Named with a locale the entry is not written in, it adds that translation (`routes/api.php:28`,
`ApiController.php:72-75`, `Operations.php:100-103`, `ContentStore.php:243-278`).

```
PATCH /api/mainstay/entries/sample/7
Authorization: Bearer mst_...
Content-Type: application/json

{"data":{"rank":5,"caption":null},"locale":"nl"}
```

### The body

As a create's ("Create", "The body"), every rule there: `application/json` only, a JSON object with
`data`, an object, and optionally `locale`; other members ignored; every other body a 422, `"data":[]`
included; up to 1 MiB taken, 413 past it from the Rust and Go apps; strings stripped at both ends and
blank as null, `locale` included; a `locale` that is not a string, or not a content locale once
stripped, a 422. A `data` or `locale` in the query string of an update is unspecified.

### The locale written

- No locale (absent, `null` or blank): the default locale. The entry must be written in it, or the
  update is a 404 and writes nothing. An update without a locale never adds a translation
  (`ContentStore.php:257-259`).
- A content locale the entry is written in: that translation is updated.
- A content locale the entry is not written in: that translation is **added**. Its localized fields
  are those given, and each one left out holds what a create would give it ("Create", "Each field"):
  its `default`, else `false` for a required boolean, else null where optional, else a 422 naming it.
  So `title`, required and localized, must be given. From then on the entry is read and listed in that
  locale too.

### The data

**Keys** are judged as a create's: exactly the type's field names, `title` included; any other key is a
422 `{"message"}` with no `errors`, reported instead of value faults.

**Each field** (`ContentStore.php:2129-2286`, `2355-2397`):

| Given | Optional field | Required field |
| --- | --- | --- |
| left out | keeps what is stored | keeps what is stored |
| `null`, or a blank string | null, even with a `default` | `false` for a boolean; else a 422 |
| a value | checked as a create checks it | checked as a create checks it |

A `default` never replaces a stored value; it applies only to a localized field of a translation being
added. A relation the field already holds is not checked again ("Relations", "Writing a relation"), nor
is a term ("Taxonomies", "Writing a terms field"), nor an image or file ("Media", "Writing an image or a file"); a terms field given replaces the whole list. A value is judged by every rule of "Create", "Each field" and the table under it: the field's
JSON type, `max`, `min`, the 32-bit range, dates and moments in two forms, options in exact case, no
NUL. A value fault is the create's 422, `errors` keyed by exactly the fields at fault. `{"data":{}}`
changes no field and is answered 200.

Whether an app checks again a stored value the update does not give is unspecified (PHP does: a value
stored under an older declaration refuses the next update, naming that field). Every value the API
stores passes the rules it was stored under, so the suite cannot tell.

### The answer

`200`, the entry's payload as `GET /entries/{type}/{id}` with the locale written answers a reader who
sees its internal fields:

- `id` and `createdAt` as they were.
- `updatedAt`: the time of the write by the server's clock, to the second, for the entry as a whole, so
  every locale reads the same one. Every update answered 200 sets it, `{"data":{}}` and a translation
  added included.
- Every field: the shared ones as now stored, the same in every locale; the localized ones of the
  locale written. Another locale's localized fields are untouched.
- `uri`: for a routed type, the path of the locale written, every locale's having been built again
  ("Paths", "Building a path").

**Nothing is half-written.** An update refused with any status changes nothing: no field, no
translation added, no stamp, in no locale. An app answers 200 only once the change is stored.

### Who may update

Nobody: 401, `WWW-Authenticate: Bearer`, on a public type as on a private one. A token: its account,
through the token, must hold each of `edit`, `edit_published` and `publish` of the type, and
`edit_others` too where the entry is not its account's own (`Policies/EntryPolicy.php:43-56`, `81-85`;
asked by `ContentStore.php:259`). Each verb is judged apart by rules 1 to 3 under "What each caller
reads", with `own` = `<verb>_<plural>` and `every` = `<verb>_entries`. Otherwise 403 `{"message"}`, with
no `WWW-Authenticate`. `edit_published` is asked because every entry this route reaches is live; an entry
not published yet is a draft, which this route does not reach ("Drafts"). An update writes live and
leaves the entry's draft as it is, which then reads over the new values. A term needs `manage` of its taxonomy instead, whoever created it ("Taxonomies", "Who
may write terms").

**Ownership.** An entry is the account's own when that account created it ("Create", "Who may
create"); every token of the account shares it. An entry without an owner, every entry of a seed
included, is someone else's to every account. An update or a delete never changes the owner.

### Which entry

`{id}` is a whole number, `[0-9]+`, naming an entry of the type that is not trashed. Anything else is a
404: an id no entry of the type has (an entry of another type's included), `0`, a trashed entry, and an
id past the signed 64-bit range. A token always gets the 404, whatever its capabilities: every token may
read the type, so it learns nothing. Nobody gets it on a public type, which nobody may read; on a
private type nobody gets 401, the entry there or not. An `{id}` of another shape (`abc`, `-1`, `1.5`,
`1e2`, `+1`) is no route: a 404 whose message is the router's.

### Order of checks

1. A bearer token that is not stored: 401, as on every route ("Access").
2. The type, as "Create", "Order of checks", step 2: nobody 401 for a private type or none, before
   anything else; otherwise 404 for a handle that is no entry type.
3. The entry is not there (above): 404; nobody on a private type 401.
4. No locale named, and the entry not written in the default locale: 404, to a token whatever its
   capabilities (it may read the type) and to nobody on a public type; nobody on a private type 401.
   This is the one look at the body before step 5, and only at its `locale`: a body names a locale
   when it is JSON sent as `application/json`, up to 1 MiB, an object, and its `locale` is a string
   not blank once stripped, or is not a string at all (such a `locale` is refused at 7). Any other body
   names none: one that is empty, not JSON, sent as another content type or with none, past 1 MiB, not
   an object, or with a `locale` that is absent, `null` or blank. So an unreadable body to such an entry
   is this 404, as in PHP, which finds the entry in the default locale missing before it
   judges the data (`ContentStore.php:257-259`); `data` is not looked at here.
5. Nobody: 401. A token without the capabilities: 403. Before any further look at the body.
6. A body past 1 MiB: 413, from the Rust and Go apps.
7. The content type, the body, `locale`, the keys, then every value: 422.
8. For a routed type, every locale's path: 422 ("Paths", "What a path may not be").

Where `locale` is bad (not a string, or a string that is no content locale) and the request also fails
at 3, 4 or 5, which is answered is unspecified (PHP: 422, as it reads the locale first), except that
a `locale` that is bad is a locale named, so step 4 does not apply to it. Among the 422s of 7, which is reported first is
unspecified, except that an unknown key is reported instead of value faults.

### Concurrent writes to one entry

What every app guarantees, as PHP does (`ContentStore.php:243-278`, `1252-1274`, `2355-2397`):

- An update writes only the fields it was given. Updates racing one another on different fields keep
  every one of them: no update undoes another's field by writing back what it read.
- Updates racing on the same field: one of the values given is kept, the one written last. There is no
  conflict check (no `ETag`, no `If-Match`), so the others are lost without notice, each having been
  answered 200 with its own value. The same holds for a localized field of one translation.
- Requests adding the same translation at once: one adds it and the others update it. The entry is
  written in that locale once, and every request is answered 200 (PHP: the unique index on
  `(parent_id, locale)`, then a second attempt that finds the row).
- `updatedAt` never goes back: of updates racing on one entry, the one that commits last carries the
  later or the same stamp. The Rust and Go apps read the clock once they hold the entry's row; each
  tests it in its own suite, since the suite cannot make writers queue.
- An update racing a delete is answered as if it came before the delete (200) or after it (404). It never
  brings a trashed entry back.
- None of this is ever a 500, on any database.

## Delete

`DELETE /entries/{type}/{id}` trashes the entry, in every locale at once (`routes/api.php:29`,
`ApiController.php:77-80`, `Operations.php:105-109`, `ContentStore.php:285-303`).

- The answer is `204` with no body (`ApiController.php:142`).
- No body is read, and no query parameter: a `locale` changes nothing.
- **Trashed** means not there to any route of this contract: `GET /entries/{type}/{id}` is a 404 in
  every locale; no listing holds it, `total` and `lastPage` do not count it and no `where` finds it; a
  second `DELETE` is a 404, and so is a `PATCH`, which adds no translation either. Its id is never given
  to another entry of the type. Restoring it and deleting it for good belong to a later slice; nothing in
  this API shows a trashed entry. (PHP keeps the row and sets `deleted_at` and `updated_at`.) Its paths
  are given back at once, in every locale ("Paths", "Building a path"). Its draft,
  if it has one, stays stored and every draft route answers 404 for it ("Drafts", "Reading"). What
  points at it is left as it is ("Relations", "Trashing a target"; for a term, "Taxonomies", "Trashing a
  term").
- A refused delete changes nothing.

### Who may delete

Nobody: 401, `WWW-Authenticate: Bearer`, on a public type as on a private one. A term needs `manage` of
its taxonomy instead, whoever created it ("Taxonomies", "Who may write terms"). A token: its account,
through the token, must hold `delete` of the type, and `delete_others` too where the entry is not its
account's own ("Update", "Ownership"), each by rules 1 to 3 as under "Who may update"
(`Policies/EntryPolicy.php:65-68`, `81-85`). `edit` and `publish` are not asked: a denial of
`edit_entries` does not stop a delete. Otherwise 403 `{"message"}`, with no `WWW-Authenticate`.

### Order of checks

1. A bearer token that is not stored: 401.
2. The type, as "Create", "Order of checks", step 2: nobody 401 for a private type or none; otherwise 404.
3. The entry is not there ("Update", "Which entry"): 404; nobody on a private type 401.
4. Nobody: 401. A token without the capabilities: 403.

### Concurrent deletes

Deletes racing one another trash the entry once. Each is answered 204 or 404, at least one 204 (PHP
answers 204 to every delete that found the entry before the first one committed). With updates, see
"Update", "Concurrent writes to one entry".

## Globals

A global is a type with **one record**, not many: a site's footer, its contact details. It is read with
`GET /globals/{type}` and written with `PUT /globals/{type}` (`routes/api.php:31-32`,
`ApiController.php:82-90`, `Operations.php:111-121`, `ContentStore.php:305-394`).

```
PUT /api/mainstay/globals/banner
Authorization: Bearer mst_...
Content-Type: application/json

{"data":{"heading":"Hallo","code":"c","quantity":2},"locale":"nl"}
```

### Declaring a global

As a type ("Declaring a type"), with `shape: "global"` and these differences (PHP: a class extending
`GlobalSet` rather than `Entry`, `Content/GlobalSet.php`):

- No `plural`. A global's capabilities are named by its **handle**: `edit_<handle>` and
  `publish_<handle>`, with the all-globals forms `edit_globals` and `publish_globals`
  (`Capabilities.php:24`, `183`). It has no other verbs: no `edit_published`, `edit_others`, `delete`.
- No implicit `title` and no `content`: its fields are exactly those declared, a rich text field among
  them where declared ("Rich text"). Field names follow the entry rules, reserved names included, `title` and
  `template` too. (PHP lets a global name a field `title`, `template` or `missing`; see "PHP behaviour
  not copied".)
- Handles share one namespace with entry types: no global and entry type have the same handle.
- No `route`: a global has no path, no `uri` and `"routed":false` ("Paths", "Declaring a route").
- Image and file fields as an entry type's, read and written alike ("Media"; the fixture's `emblem`).
- No terms field: only an entry type holds terms ("Taxonomies", "Declaring a terms field";
  `Mainstay.php:964-966`). A global points at terms, if it must, with a relation to the taxonomy, which
  is an entry type to a relation. So a global's `PUT` writes no terms.

`GET /types` lists globals with the entry types, in declaration order, under the same rules (nobody the
public ones, a token all). A global's description is an entry type's (`Operations.php:166-182`) with
`"shape":"global"`, `routed` false and `input` holding only the declared fields the caller may see (an
empty `properties` is `{}`). Nothing else in this contract names a global's shape.

### The global payload

```json
{"id":1,"type":"banner","locale":"nl","createdAt":"2026-12-09T10:42:16Z","updatedAt":"2026-12-09T10:42:17Z","heading":"Hallo","code":"c", ...}
```

As "The entry payload", without `uri` and without `title` (`Payload.php:24-40`; `uri` is an entry's
only). `id` is a positive integer, the same in every locale, never changed by a write; nothing else about
it is specified. `createdAt` is the time of the global's first write, in any locale, and `updatedAt` that
of its last, the same in every locale. Every declared field the reader may see is present, null where
optional and unset; an internal one is absent for a reader who may not see it.

### Reading

`GET /globals/{type}?locale=` reads it in one locale, `locale` read exactly as on `/entries` ("Locales":
trimmed, absent or empty the default, anything that is no content locale a 422).

- A global holds nothing until it is written, and is written per locale, as an entry is translated
  (`ContentSchema.php:100-150`: the same two tables, the main one unique on the site). **A global not
  written in the locale read is a 404**, never written included: there is no fallback to another locale
  and no record of defaults (`ContentStore.php:305-321`). So a fresh install answers 404 for every global
  in every locale.
- Who reads is as for an entry type ("Access"): nobody reads a public global and is refused a private
  one with 401 (written or not, whatever the locale holds); any token reads every global. No read
  answers 403. Internal fields are seen through the token by rules 1 to 3 of "What each caller reads",
  with `own` = `edit_<handle>` and `every` = `edit_globals` (`GlobalPolicy.php:22-25`). So `edit_entries`
  shows no global's internals, and a denial of `edit_entries` hides none.
- Order: a bearer token that is not stored, 401; to nobody, a handle that names no type nobody reads (a
  private global, a private entry type or taxonomy, none), 401, before anything else ("Access", "Nobody and
  what is not public"); a handle that is no global, 404; a bad `locale`; nobody on a private global, 401;
  not written in the locale, 404. Where nobody sends a private global a bad `locale`, 401 or 422 is
  unspecified, but it is what a handle no type has gets (PHP: 401 for both).
- `depth` as on `/entries` ("Relations", "Reading: depth").

### Writing

`PUT` changes the global in one locale, live at once, and answers it with `200`, the payload as
`GET /globals/{type}` with the locale written answers a reader who sees its internal fields.

**A merge, not a replacement.** Despite the verb, a `PUT` is what `PATCH` is to an entry: **only the
fields given change**, and every field left out keeps what is stored, in the locale written and in
every other (`ContentStore.php:323-340`, "Only the keys given change"). There is no way to reset a
global to its defaults but to give every field.

**The body** is an update's ("Update", "The body"), every rule: `application/json` only; a JSON object
with `data`, an object, and optionally `locale`; every other body a 422, `"data":[]` included; up to 1 MiB
taken, 413 past it from the Rust and Go apps; strings stripped at both ends and blank as null, `locale`
included; a `locale` that is not a string, or not a content locale once stripped, a 422.

**The locale written:**

- No locale (absent, `null` or blank): the default locale, which the global must be written in already,
  or the write is a **404** and writes nothing. So the **first write of a global names its locale**; a
  `PUT` without one never writes a global or a locale that is not there (`ContentStore.php:353-355`,
  "the request's language never creates content").
- A content locale the global is written in: that locale is updated.
- A content locale it is not written in: that locale is **written**, and the global itself where it was
  never written. Each field left out then holds what a create would give it ("Create", "Each field"): a
  shared field already stored keeps its value; otherwise its `default`, else `false` for a required
  boolean, else null where optional, else a 422 naming it. So the first write gives every required
  field without a default, and adding a locale gives every such localized one.

**Each field**, keys and values exactly as "Update", "The data": exactly the declared field names (any
other key, `title`, `content`, `template`, `id`, a field of another global, is a 422 `{"message"}` with no `errors`,
reported instead of value faults); left out keeps what is stored; `null` or blank is null where optional,
even with a `default`, `false` for a required boolean, else a 422; a value is judged by every rule of
"Create", "Each field" (the field's JSON type, `max`, `min`, the 32-bit range, dates and moments in two
forms, options in exact case, no NUL), a fault the create's 422 with `errors` keyed by exactly the fields
at fault. `{"data":{}}` on a locale that is there changes no field and is answered 200.

**The answer.** `id` and `createdAt` as they were (the first write sets both); `updatedAt` the time of
the write, for the global as a whole, so every locale reads the same one, every write answered 200
setting it, `{"data":{}}` and a locale added included; the shared fields as now stored, the same in
every locale; the localized ones of the locale written, another locale's untouched.

**Nothing is half-written.** A write refused with any status changes nothing: no field, no locale added,
no stamp, and a global never written stays unwritten in every locale (`ContentStore.php:2129-2286`,
validation before one transaction). An app answers 200 only once the change is stored.

### Who may write

Nobody: 401, `WWW-Authenticate: Bearer`, on a public global as on a private one. A token: its account,
through the token, must hold `edit` and `publish` of the global (`GlobalPolicy.php:27-35`,
`ContentStore.php:350`), each judged apart by rules 1 to 3 under "What each caller reads", with `own` =
`<verb>_<handle>` and `every` = `<verb>_globals`. The entry forms count for nothing here: a token of
`edit_entries` and `publish_entries` is refused, a denial of `edit_entries` stops nothing. Otherwise 403
`{"message"}`, with no `WWW-Authenticate`.

**No owner.** A global belongs to no account: whoever holds the capabilities writes it, whoever wrote it
before, and nothing records who did.

### Order of checks

1. A bearer token that is not stored: 401, as on every route.
2. The type. Nobody: 401 for a handle that names no type nobody reads, a private type of any shape or
   none, before anything else ("Access", "Nobody and what is not public"). A token, and nobody naming a
   public entry type or taxonomy: 404 for a handle that is no global.
3. Nobody: 401. A token without the capabilities: 403. Before any look at the body, so a body that is not
   JSON, an unknown key or a bad value from such a caller is still a 401 or a 403, and so is a write
   without a locale to a global not written in the default one.
4. A body past 1 MiB: 413, from the Rust and Go apps, whatever it holds.
5. No locale named, and the global not written in the default locale: 404. A body names a locale as under
   "Update", "Order of checks", step 4, so an unreadable body (not JSON, another content type, not an
   object) names none and is this 404, as in PHP, which looks for the translation before it judges the
   data (`ContentStore.php:353-355`).
6. The content type, the body, `locale`, the keys, then every value: 422.

Where `locale` is bad and the caller is refused at 3, which is answered is unspecified (PHP: 422, as it
reads the locale before it authorizes; nobody on a private global is refused at 2). A bad `locale` is a locale named, so step 5 does not apply to it.
Among the 422s of 6, which is reported first is unspecified, except that an unknown key is reported
instead of value faults.

### Drafts of a global

A global has one draft, saved with `POST /drafts` and `type` its handle and no `entry`, read with
`GET /drafts?type=<handle>`, and published or discarded by the draft's id, as "Drafts" says. Saving needs
`edit` of the global and publishing only `publish`, as "Who may write" judges them; a `PUT` writes live and
leaves the draft as it is. The first save of a global never written names its locale, as its first `PUT`
does, and publishing it is the global's first write; until then `GET /globals/{type}` is the 404 of a
global not written.

### No list, no trash, no entries

- No route lists globals: `GET /globals` is a 404, its message the router's.
- `POST`, `PATCH` and `DELETE /globals/{type}` are **405**, changing nothing; a global is never created,
  trashed or deleted as far as the API is concerned. The 405's message is not looked at.
- A global is no entry type and an entry type no global: `/entries/{global}` and `/entries/{global}/{id}`
  are 404 for every method, and `/globals/{entry type}` is 404 (`Operations.php`, `type()`). To nobody that
  holds only for a public type: `/entries/{private global}` and `/globals/{private entry type}` are the 401
  of a handle no type has, every method ("Access", "Nobody and what is not public").
- No `where`, `sort`, `page` or `perPage`: there is one record.

### Concurrent writes to one global

What every app guarantees, as PHP does (`ContentStore.php:342-394`, the unique index on the main table's
site and on `(parent_id, locale)`):

- First writes racing, in one locale or several: the global is written once, every request answered 200,
  one `id`; each locale named is written, holding one of the values given in it.
- Requests adding the same locale at once: one adds it and the others update it; every one is 200.
- Writes racing on different fields keep every one of them; on the same field, the one written last is
  kept, the others lost without notice, each having been answered 200 with its own value. There is no
  conflict check (no `ETag`, no `If-Match`).
- `updatedAt` never goes back, as for an entry ("Update", "Concurrent writes to one entry").
- None of this is ever a 500, on any database.

### The fixture globals

`fixtures/seed.json` declares `banner` (public: `sample`'s fields, with a required localized `heading`
in the title's place) and `vault` (private: a localized optional `text` and an internal `secret`), and
writes neither: the suite writes them, and its first tests need them unwritten, so **the suite needs the
seed loaded afresh before it runs** (every run reseeds). The role `banner_writer` (`edit_banner`,
`publish_banner`) and its account `banner-writer@example.test` with tokens `banner_writer` (`*`),
`banner_edit_only` and `banner_publish_only`; the account `banner-locked@example.test`, an administrator
denied `publish_banner`, with `banner_locked` (`*`); and the admin's `admin_globals` (`edit_globals`,
`publish_globals`) are there for "Who may write".

## Relations

A relation field points at other entries: a story's author, its editors, the pages a menu lists
(`Fields/Relation.php`). A terms field is a list relation to one taxonomy kept in rows of its own, under
"Taxonomies"; what this section says of relations does not hold for it unless that section says so. What it points at is a **target**; the entry or global holding the field is
the **referrer**. Each stores only the target's id, with no foreign key, so a target can be trashed
while referrers keep pointing at it.

### Declaring a relation

A field of `type: "relation"` declares, beside `name`, `required` and optionally `localized` and
`internal` as every field does ("Declaring a type"):

- `to`: the target types, a non-empty list of entry type handles, each once, the declaring type
  itself allowed. A global is never a target, of an entry or of a global; a global may hold relation
  fields to entry types (`Relation.php:47-77`: PHP refuses a class that is not an entry).
- `many`: `true` for a list of targets, `false` (the default) for one.

A relation declares no `default`, `min` or `max`. Required means: one target, never null, for a
relation to one; at least one target for a list (`Relation.php:110-125`). An optional relation to one
is null where none is chosen; an optional list is `[]`, never null.

A target's **reference** is how a write names it and how a read shows it when it does not embed it:

- the target's `id`, a JSON integer, where `to` names one type;
- `{"type": "<handle>", "id": <id>}` where `to` names several, since each type numbers its own entries.

In the type description (`input`), the fragment is `{"type":"integer"}` for a reference to one type and
`{"type":"object","properties":{"type":{"enum":[...to]},"id":{"type":"integer"}},"required":["type","id"],"additionalProperties":false}`
to several (`Relation.php:255-266`). A list is `{"type":"array","items":<fragment>}`. A relation to one
widens its fragment's `type` with `"null"` **whether or not it is required**: PHP's schema follows the
property, which a relation to one must declare nullable (`Relation.php:96-105`, `Field.php:321-341`).
That is kept so a description reads the same from every app.

The `enum` names every type in `to` only to a caller who may read every one of them (any token). To a caller
who may not read one of them (nobody, where a type in `to` is private) the `type` member is
`{"type":"string"}` instead, list or not, nullable or not, the rest of the fragment unchanged: an `enum`
would name the private type to it, and the reference to a target of that type, which a read still hands it
("Reading: depth"), must be taken all the same (`Relation.php:267-291`, `Operations.php:194-198`; "Schema",
"Each field type").

Relation fields are never sort keys: `sort` naming one is a 422 (see "Where and sort" below).

### Reading: depth

`GET /entries/{type}`, `GET /entries/{type}/{id}` and `GET /globals/{type}` take `?depth=`, how many
levels of relations a read follows (`ApiController.php:53`, `59`, `84`, `Operations.php:186-197`).

- Absent or empty: **1**. Otherwise a whole number, `-?[0-9]+`, or a 422 (`abc`, `1.5`, `1e1`,
  `true`); `+1` and ` 1` are unspecified as for `page`. Below 0 is a 422
  (`ContentStore.php:1425-1431`).
- At most **1** for nobody and **3** for a token, any token; deeper is a 422
  (`Operations.php:34-36`, `190-197`).
- Which of a `depth` 422, a 401 or a 404 is answered where a request has two of them is unspecified,
  but nobody naming a private type is answered what it is answered naming none (PHP judges a bad number
  before everything, and the type before a depth too deep: 401 for both).
- `GET /`, `/types` and `/types/{type}` ignore `depth`. A write's answer (create, update, global
  `PUT`) is read at depth 1, as a read with no `depth` is (`ContentStore.php:1415-1423`); a `depth` sent
  with a write is unspecified, and the suite sends none.

At depth 0 every relation reads as its references. At depth `d` ≥ 1 each reference whose target the
read **may embed** is replaced by the target's payload, as `GET /entries/{target}/{id}` with the same
`locale` and depth `d - 1` answers the same reader; every other reference stays as it is. A list keeps
the order written, embedded and bare references mixed. A target may embed when all of these hold
(`ContentStore.php:1433-1514`, `Content/Entry.php:66-79`):

- it is not trashed;
- it is written in the locale read (there is no fallback, as for every read);
- the reader may read its type: nobody a public type only, a token every type ("Access").

So an embedded entry is in the locale read, carries `locale`, `uri` and its stamps as any payload does,
and holds the internal fields of its own type only where the reader sees that type's ("What each caller
reads"): `edit_samples` shows a link's embedded samples' internals, not the link's own type's. An
internal relation field the reader may not see is absent, and nothing behind it is read.

What a read shows does not tell why a reference stayed bare: a private target to nobody, a trashed one,
one not written in the locale, one past the depth, and one that never existed all read as the same
reference. An entry named twice, in two fields or a field and a nested one, is embedded wherever it is
named, each copy whole. A cycle (an entry pointing at itself, two pointing at each other) is followed
only as deep as asked, so it ends in a reference.

A global's relation fields read exactly as an entry's, at the depth its `GET` asks for.

### Writing a relation

A create, an update and a global's `PUT` write a relation field under every rule of "Create", "The
data" (keys, strings stripped at both ends and blank as null, nothing half-written), and these:

| Given | Relation to one | List |
| --- | --- | --- |
| left out, on a create or a translation added | null; a 422 where required | `[]`; a 422 where required |
| left out, on an update | kept | kept |
| `null`, or a blank string | null; a 422 where required | `[]`; a 422 where required |
| `[]` | a 422 | `[]`; a 422 where required |
| a value | a reference, below | a JSON array of references, below |

A **reference** given is:

- to one type: a JSON number whose value as written is whole and at least 1, as an `integer` field's
  is judged (`5`, `5.0` and `5e0` are 5; `0`, `-1`, `5.5` are 422s), up to `9223372036854775807`;
- to several: a JSON object with exactly the members `type` and `id`, `type` a string naming one of
  `to` exactly (stripped like every string; `Sample` is not `sample`), `id` as above. A missing member,
  another member, or anything but an object is a 422.

A value of another JSON type is a 422 whatever it holds: a string id (`"5"`), `true`, an object where
an id goes, an id where an object goes, a list on a relation to one, an object or a number on a list,
`null` inside a list. A list names each target **once**: the same type and id twice is a 422.

Each target named must be **there**: an entry of the type named (for a reference to one type, of that
type), not trashed, in any locale; one not written in the locale of the write is taken, and reads as a
reference there. An id no entry of that type has, a trashed entry's, and a type the field does not name
are 422s. A target the writer may not read would be refused as one that is not there (PHP: `present`,
`ContentStore.php:2347-2357`); every token reads every type and nobody writes, so the API never reaches
it. An entry may point at itself once it is there: a create naming the id it is about to be given names
a target that is not there yet, a 422.

On an update and a `PUT`, a reference the field **already holds** (the same type and id, in the
locale written for a localized field) is not checked again: a list written back as a read handed it
out keeps a target trashed since. Any reference the field does not hold must be there, a trashed
target's in another field of the same entry included (`ContentStore.php:2236-2283`).

**Errors.** A fault is the create's 422 with `errors` ("Create", "Errors"). Its keys are the field's
name, or the name followed by `.` and a place inside the value (`many.2`, `either.id`); which place is
named is not part of the contract, and the suite compares only the part before the first `.`. A target
that is not there may be reported only once the request has no other value fault: an app may leave
such a field out of `errors` while it reports a value of the wrong shape (PHP checks targets after every
other rule has passed). The suite sends one kind of fault at a time.

**The answer** is the payload at depth 1, as "Reading: depth" says; so a writer whose token does not see
a target type's internal fields gets that target embedded without them.

**Limits.** No app limits how many references a list holds; only the body's size does.

### Where and sort

`where` takes a relation to one entry of one type as a key (`ContentStore.php:1855-1864`,
`1928-1952`). Its value is a target's id, a JSON number whose value is whole and at least 1, and the
operators are `=`, `!=`, `in` and `not_in`, with `null` as for every field ("Where", "Null"): `{"author":3}`
lists the entries whose author is entry 3, `{"file":null}` those with none. It compares the id stored,
whatever became of the target: a trashed target's id still finds its referrers. An id written with a
point or exponent (`3.0`) is unspecified (PHP: 422). A value of another JSON type is a 422 (PHP
differs, see "PHP behaviour not copied"), as are `0`, a negative id, `true`, a list or an object where
the id goes, and the ordering operators `<`, `<=`, `>`, `>=` (PHP compares ids; not tested).

A list, or a relation to several types, is no `where` key: any condition on one is a 422 (PHP: kept as
JSON, `ContentStore.php:1946-1950`). No relation field is a `sort` key: a 422 (PHP sorts a relation to
one entry of one type by the id; not tested).

### Trashing a target

Trashing an entry ("Delete") changes nothing that points at it: no referrer is written, its
`updatedAt` stays, its stored reference stays and reads at depth 0 as before. At any depth the
reference stays bare, since a trashed target never embeds. `where` on the id still finds the referrer.
An update of the referrer keeps the reference unless it gives the field anew; giving it back unchanged
is allowed, naming the trashed target anywhere else is a 422 ("Writing a relation").

### Writing while a target is trashed

A write naming a target, racing a delete of that target, is answered as if it came before the delete
(201 or 200, the reference stored) or after it (a 422 naming the field). The delete is answered 204
either way. A reference stored so points at a trashed entry, which reads as any trashed target's does.
Never a 500, on any database. (PHP checks the targets before its transaction and does not lock them,
`ContentStore.php:2236-2283`.)

### Cost

PHP reads each level of a read's relations with one query per target type, however many references
there are (`ContentStore.php:1433-1514`, `whereIntegerInRaw`). No app makes a query per reference or per
entry: the queries a read makes are bounded by the depth and the number of target types, except that an
app may split a long list of ids into queries of a fixed, large number of ids each (Rust: 10 000), and
so add one query for each further such batch. The suite cannot see this; each app tests it in its own
suite.
The answer is bounded by `perPage` (100), the depth (1 or 3) and the length of a list; PHP bounds the
last only by its body size, so a read at depth 3 of lists written long can be enormous. No app caps
it (the owner's decision: as PHP).

### The fixture relations

`fixtures/seed.json` declares, after the earlier types:

- `person` (public): a localized `bio`, an internal `rate` and `mentor`, a relation to one `person`.
  Persons 1 and 2 are each other's mentor; person 3 is written in `en` only.
- `dossier` (private): `code` and an internal `secret`. Dossier 2 is written in `en` only.
- `story` (public, read only): `author` (one `person`), `editors` (a list of `person`), `file` (one
  `dossier`) and `refs` (a list of `person` and `story`). Story 1 names person 1 as author and among
  its editors (`[3, 1]`), dossier 1, and in `refs` story 2, person 2 and itself; story 2 names person 3
  and dossier 2, which are not written in `nl`; story 3, `en` only, names nobody but person 3 in `refs`.
- `link` (public), which the suite writes to as it does to `sample`: `lead` (one `sample`, required),
  `either` (one `sample` or `scrap`), `many` (a list of `sample`) and `mixed` (a list of `sample` and
  `scrap`). It has no entries in the seed.
- `board` (public global): `lead` (one `sample`, localized) and `picks` (a list of `sample` and `scrap`,
  required). Not written in the seed; the suite writes it once, so **its first tests need it unwritten**.
- The token `admin_links` (`edit_links`, `edit_published_links`, `edit_others_links`, `publish_links`,
  `delete_links`, `delete_others_links`) writes links without seeing `sample`'s internal fields.

A seed's relation values are references as a read at depth 0 shows them, naming entries of the seed by
their fixture ids. A seed command stores them as given, after loading every entry, since they may name
entries loaded later or each other (PHP: `php/prepare.php` leaves them out of its creates and puts them
in the rows it writes back). The loader takes shared relations only.

### Left to later slices

Restoring a target or deleting it for good. How `/schema` describes a relation is under "Schema". Terms
are under "Taxonomies". A relation field inside a block reads and writes as this section says, its depth
counted from the entry holding the content ("Blocks", "Relations, media and access"); a rich text document
holds no reference to an entry.

## Taxonomies

A **taxonomy** is a type whose entries are **terms** that group entries: tags, topics, categories
(`Content/Taxonomy.php`). A **terms field** on an entry type holds a list of one taxonomy's terms
(`Fields/Terms.php`). A term is an entry in every way this contract has: it is read, created, updated
and trashed over `/entries/{taxonomy}`, written in locales, its `title` implicit and localized. What
differs is who may write it, what its description says, and that a terms field points at it.

### Declaring a taxonomy

As an entry type ("Declaring a type"), with `shape: "taxonomy"`, a `handle`, `label`, `plural`,
`public` and `fields` (PHP: a class extending `Taxonomy`, which extends `Entry`, `Taxonomy.php:11`).
Its fields are any of "Field types", localized and internal ones included, so a term's name (`title`)
and any slug it declares are translated per locale like any field. Handles share the one namespace of
entry types and globals.

- **Flat.** A term has no parent and no children; there is no hierarchy, no ordering of terms beyond
  `sort`, and no field that says which entries hold a term (`Taxonomy.php:5-10`: "Flat.").
- Nothing about a term is unique but its id: two terms may have the same title or slug, in one locale or
  several.
- A term has no owner anyone asks about ("Who may write terms").

`GET /types` lists a taxonomy with the other types, in declaration order, under the same rules (nobody
the public ones, a token all). Its description is an entry type's with `"shape":"taxonomy"`
(`Operations.php:171-175`); `input` holds `title` and its declared fields the caller may see.

### Declaring a terms field

A field of `type: "terms"` declares `of`, the handle of one taxonomy, beside `name` and `required`.

- A terms field holds a **list**, never one term: `[]` where it holds none, never null.
- `required: true` means at least one term; `false` (the default) allows `[]` (`Relation.php:112-115`).
- It is never `localized`: an entry holds the same terms in every locale, and each term is translated
  itself (`Terms.php:39-41`, the pivot has no locale). It may be `internal`. It declares no `default`,
  `min` or `max`.
- **Entry types and taxonomies hold terms**: a term is an entry, so a taxonomy may declare a terms
  field as an entry type does. A global declares none
  (`Mainstay.php:950-966`), so a global's `PUT` never writes terms.
- **One field per taxonomy** on a type: two terms fields of one type naming the same `of` are refused
  (`Mainstay.php:968-970`). Two taxonomies may each have a field on one type.
- `of` names a declared taxonomy; an entry type or a global is no `of` (`Terms.php:35-37`).

In the type description (`input`) its fragment is `{"type":"array","items":{"type":"integer"}}`,
required or not, as a list relation's to one type is ("Relations", "Declaring a relation";
`Relation.php:255-266`).

### Routes for terms

There is no route of its own for taxonomies or terms in PHP's JSON API (`routes/api.php`): terms are
read and written over the entry routes with the taxonomy's handle, and a terms field is written with
its entry.

| Route | For terms |
| --- | --- |
| `GET /entries/{taxonomy}`, `GET /entries/{taxonomy}/{id}` | a taxonomy's terms, read as "Listing", "Locales", "Where", "Access" read any type's entries |
| `POST /entries/{taxonomy}` | creates a term, as "Create" says, with the capabilities below |
| `PATCH /entries/{taxonomy}/{id}` | updates or translates a term, as "Update" says |
| `DELETE /entries/{taxonomy}/{id}` | trashes a term, as "Delete" says ("Trashing a term" below) |
| `POST`, `PATCH /entries/{type}` | write an entry's terms fields, below |

Admin-only in PHP and not part of this contract: creating a term by typing its name in an entry's tag
input (`Http/Form.php:190-250`, `Terms.php:55-73`, the `new:` chips), which finds a term by the slug
its name makes or creates one in every locale; the API takes ids only. Restoring a term and deleting
one for good belong to a later slice.

### Who may write terms

Reading a taxonomy is reading any type ("Access"): nobody reads a public one and is refused a private
one with 401, any token reads every one, no read answers 403. A term's internal fields are seen where the
token's account holds `manage` of the taxonomy (`TermPolicy.php:22-25`), by rules 1 to 3 of "What each
caller reads" with `own` = `manage_<plural>` and `every` = `manage_terms`. So `edit_entries` shows no
term's internals, and a denial of `edit_entries` hides none.

Creating, updating and trashing a term need one capability, `manage` of the taxonomy, judged the same
way (`TermPolicy.php:27-64`, `Capabilities.php:26`, `184`). A taxonomy has no other verbs: no `edit`,
`publish`, `edit_published`, `edit_others`, `delete` or `delete_others`, so **whose term it is never
matters**: any account managing the taxonomy updates and trashes a term another created. Nobody is
401 with `WWW-Authenticate: Bearer`; a token without `manage` is 403 `{"message"}`. The entry forms count
for nothing here: `*` on the token of an account whose role holds no `manage` is refused, as is a token
of every `*_entries`. The order of checks is the entry route's ("Create", "Update", "Delete"), with
`manage` in place of the entry capabilities.

**Tagging is the entry's write.** Writing a terms field needs only what writing the entry needs
("Create", "Who may create"; "Update", "Who may update"), never `manage` of the taxonomy.

### Writing a terms field

A create and an update write a terms field under every rule of "Create", "The data" (keys, strings
stripped at both ends and blank as null, nothing half-written), as a list relation to one type is
written ("Relations", "Writing a relation"):

| Given | Optional terms field | Required terms field |
| --- | --- | --- |
| left out, on a create | `[]` | a 422 |
| left out, on an update or a translation added | kept | kept |
| `null`, or a blank string | `[]` | a 422 |
| `[]` | `[]` | a 422 |
| a value | a JSON array of term ids, below | the same, at least one |

- A **term id** is a JSON number whose value as written is whole and at least 1, up to
  `9223372036854775807`, as a relation's id is judged (`5`, `5.0` and `5e0` are 5). A term is named by
  **id only**: a title, a slug, `{"new": ...}`, a string id (`"5"`), `true` and `null` inside the list are
  422s. A value that is not a JSON array (a number, a string, an object, `{"0":1}` included) is a 422.
- Each term **once**: the same id twice is a 422.
- **Order is kept.** The list reads back in the order written, at every depth, in every locale; writing
  the same terms in another order is a change of order, not a no-op.
- Each id must name a term of the field's taxonomy that is **there**: not trashed, in any locale; one not
  written in the locale of the write is taken, and reads as a reference there. An id no term of that
  taxonomy has, a trashed term's, and a term of **another taxonomy** (which has its own ids: `topic` 50 on
  a field of `tag` names `tag` 50) are 422s. **No term is created by a write.**
- On an update, a term the field **already holds** is not checked again: written back as a read handed it
  out, a list keeps a term trashed since (`ContentStore.php:2236-2283`). Any term the field does not hold
  must be there.
- An update giving the field **replaces the whole list**: terms not given are taken off, new ones added,
  the rest moved to their new place. There is no add-one or remove-one; to add a term, give the list
  with it. A translation added by an update leaves the terms alone unless it gives them, since they are
  shared.
- No limit on how many terms a list holds, but the body's size (the owner's decision: as PHP).

**Errors** are a relation's: the create's 422 with `errors`, its keys the field's name or the name, `.` and
a place inside the value (`tags.1`); the suite compares only the part before the first `.`. A term that
is not there may be reported only once the request has no other value fault.

**The answer** is the entry's payload at depth 1, as for any write.

### Reading terms

A terms field reads exactly as a list relation to one type ("Relations", "Reading: depth"):

- At depth 0, the list of term ids in the order written.
- At depth `d` ≥ 1, each term the read **may embed** is replaced by its payload, as
  `GET /entries/{taxonomy}/{id}` with the same `locale` and depth `d - 1` answers the same reader; every
  other stays its id. A term may embed when it is not trashed, is written in the locale read, and the
  reader may read the taxonomy (nobody a public one only). So nobody reading a public entry type at
  depth 1 sees a private taxonomy's terms as ids, and a term not translated into the locale read stays
  an id there.
- An embedded term holds its taxonomy's internal fields only where the reader sees them (`manage`,
  above), whatever the reader sees of the entry type.
- The same in every locale: the list is the entry's, not the translation's.

A term's own payload is an entry payload ("The entry payload"), `type` the taxonomy's handle and
`uri` null, as no fixture taxonomy declares a route (one that does gives its terms paths, "Paths").
Nothing in it lists the entries holding it; `where` does that.

### Where on terms

A terms field is a `where` key on a listing of its entry type: the **entries holding a term**
(`ContentStore.php:1821-1847`).

- `{"tags": 3}` or `{"tags": {"=": 3}}`: the entries holding term 3.
- `{"tags": {"in": [3, 5]}}`: the entries holding term 3 or term 5 or both. `{"in": []}` matches nothing.
- Several operators on one key, and several terms fields, are each a condition, all of which must hold
  (AND): `{"tags": {"=": 3, "in": [5, 6]}}` holds 3 and one of 5 and 6.
- A term id is judged as in a write: a JSON number, whole, at least 1; a value of another JSON type
  (`"3"`, `true`), `0`, a negative id, `null` (alone, after `=`, or inside `in`), a list where the id goes
  and anything but a JSON array after `in` are 422s. An id written with a point or exponent (`3.0`) is
  unspecified (PHP: 422). An id no term has is no fault: it matches nothing.
- Only `=` and `in`. `!=`, `not_in`, `<`, `<=`, `>`, `>=` are 422s; there is no "holds no term" and no
  "holds none of these" (PHP: "the other operators wait for something that needs them").
- **A trashed term matches nothing**: `{"tags": 3}` lists no entry while term 3 is trashed, though each
  entry still holds it (unlike a relation's `where`, which finds the referrers of a trashed target). A
  term counts in every locale: one not written in the locale listed still finds the entries holding it.
- Who may filter: a terms field the caller may see, as every key. A term of a private taxonomy filters a
  public type's listing for nobody too: the filter names an id, which nobody already reads at depth 0.
- `total` and `lastPage` count the matching entries, as under "Where".

A terms field is never a `sort` key: a 422 (`ContentStore.php:1902-1904`). A taxonomy's own fields are
`where` and `sort` keys on `/entries/{taxonomy}` as any type's are.

### Trashing a term

`DELETE /entries/{taxonomy}/{id}` trashes the term ("Delete"), with `manage`. Nothing that holds it is
written: no entry's `updatedAt` changes, and each entry still holds it in its place, so at depth 0 it
reads as its id where it was, and at any depth it stays an id, since a trashed term never embeds. `where`
finds no entry by it ("Where on terms"). An update writing the list back unchanged keeps it; naming it in a
list that did not hold it is a 422. Trashing an entry leaves its terms as they are; a trashed entry is
listed by no `where`.

Updating a term (its title in a locale, any field) changes nothing that holds it either; an entry
embedding it reads the term as it now is.

### Concurrent writes to terms

A terms field is one field of its entry ("Update", "Concurrent writes to one entry"): updates racing on
it keep one of the lists given whole, the one written last, never a mix of two; updates racing on another
field keep both. A write naming a term, racing a delete of that term, is answered as if it came before the
delete (the term stored) or after it (a 422 naming the field); never a 500.

### The fixture taxonomies

`fixtures/seed.json` declares, after the earlier types:

- `tag` (public taxonomy): a localized `slug` and an internal `note`. Tags 1 (Red, Rood) and 2 (Blue,
  Blauw, no `nl` slug) are written in `en` and `nl`, tag 3 (Green) in `en` only.
- `topic` (private taxonomy, no fields): topics 50 (Science) and 51 (Art), in `en` and `nl`. Their ids are
  ones no tag has, so a topic's id on a field of `tag` names no tag.
- `label` (public taxonomy, no fields): no terms in the seed. The suite creates, updates and trashes its
  terms, as it writes `sample`.
- `guide` (public, read only): `tags` (terms of `tag`) and `topics` (terms of `topic`). Guide 1 holds tags
  `[2, 1]` and topic 50; guide 2 tags `[3, 1]`, `en` only tag 3 first, and topics `[51, 50]`; guide 3
  nothing; guide 4, `en` only, tag 2.
- `card` (public), which the suite writes: `tags` (terms of `tag`) and `labels` (terms of `label`,
  required). No entries in the seed.
- Tokens of `admin@example.test`: `admin_labels` (`manage_labels`), `admin_terms` (`manage_terms`) and
  `admin_cards` (every verb of `cards`, no `manage`).

A seed's terms value is a list of term ids, by fixture id. A seed command stores them, in order, after
loading every entry (PHP: `php/prepare.php` leaves them out of its creates and inserts the pivot rows
once every type is loaded).

### Left to later slices

Restoring a term and deleting it for good (PHP then deletes its rows in every entry's list,
`ContentStore.php:873-881`), a term's rendered page, creating terms by name, terms in
revisions, and hierarchies, which PHP does not have.

## Rich text

A **rich text** field holds a **document**: prose with headings, paragraphs, quotes, lists, code, links
and emphasis, as one JSON tree (`Fields/RichText.php`, `Content/Document.php`). Every entry type, a
taxonomy included, also holds one it does not declare, `content` ("The implicit content"). A document is
**data**: an app takes it, checks it against the closed schema below, stores it and answers it as written.
No app renders it, stores HTML for it or answers HTML. The schema is ProseMirror's JSON, the one the
admin's editor declares (`packages/editor/src/schema.ts`).

This is where stored cross-site scripting would get in, so the schema is closed: every node type, mark,
member and attribute a document may hold is listed here, and anything else is refused with a 422 and
never stored.

### Declaring a rich text field

A field of `type: "richText"` declares `name`, `required` and optionally `localized` and `internal`, as
every field does ("Declaring a type"). It declares no `default`, `min` or `max` (PHP: a property typed
`Document`, `RichText.php:24-29`, whose default can only be null).

- `required: true`: never null in a payload, except where what is stored is no document ("Reading"); a
  write must give it a document.
- `required: false`: null where none is stored (PHP: a nullable `?Document`).

In the type description (`input`) its fragment is the root of a document only, not its nodes
(`RichText.php:76-85`):

```json
{"type":"object","properties":{"type":{"const":"doc"},"content":{"type":"array"}},"required":["type","content"]}
```

with `type` widened to `["object","null"]` where the field is optional (`Field.php:321-341`). No
`additionalProperties`; the nodes are this section's to describe.

### The implicit content

Every entry type and every taxonomy holds `content`: rich text, optional and localized, which a
declaration does not list (`Entry.php:42-43`, `#[Content(localized: true)]`). It comes right after
`title` in `input.properties`, an exception to key order not being part of the contract ("The entry
payload"), and is null where nothing is stored, every seeded entry included. It is a rich text field in every way this section has: written by a create, an update and a
translation added under the key `content`, read in every payload, described in `input`. No declared
field may be named `content` ("Declaring a type"). A global has neither `title` nor `content`: `content`
in a global's `PUT` is a key no field has, a 422 ("Globals", "Writing").

A type that names blocks lets its content hold site blocks besides text, as "Blocks" says.

### The document

A document is a JSON object, its **root**, `{"type": "doc", "content": [...]}`. The root and every node
in it is a JSON object with these members and **no other**:

| Member | Holds | Where |
| --- | --- | --- |
| `type` | a string naming a node type below, exactly (`Paragraph` is not `paragraph`) | every node, required |
| `attrs` | a JSON object of attributes the node type takes, each optional | optional |
| `content` | a JSON array of child nodes; absent is none | optional |
| `marks` | a JSON array of marks; absent is none | optional |
| `text` | a JSON string, not empty | a `text` node only, and required there |

A member that is present holds its JSON type: `null` is no object or list, so `"attrs": null`,
`"content": null` and `"marks": null` are 422s, as is a list where an object goes and the reverse. How an
empty one of the other shape (`"attrs": []`, `"content": {}`) is taken, and how an empty `attrs` is
answered, are unspecified ("PHP behaviour not copied", 90).

**Node types** (`Document.php:40-56`), each holding what the table says and nothing else:

| `type` | Holds, in `content` | `attrs` |
| --- | --- | --- |
| `doc` | one or more block nodes | none |
| `paragraph` | any number of inline nodes, none included | none |
| `heading` | any number of inline nodes | `level` |
| `blockquote` | one or more block nodes | none |
| `code_block` | any number of `text` nodes, unmarked | none |
| `bullet_list` | one or more `list_item` | none |
| `ordered_list` | one or more `list_item` | `order` |
| `list_item` | a `paragraph`, then any number of block nodes | none |
| `horizontal_rule` | nothing | none |
| `hard_break` | nothing | none |
| `text` | nothing; its `text` | none |

The **block nodes** are `paragraph`, `heading`, `blockquote`, `code_block`, `bullet_list`,
`ordered_list` and `horizontal_rule`; the **inline nodes** `text` and `hard_break`. `doc` is the root
and nowhere else; `list_item` is in a list and nowhere else. "Holds nothing" means `content` absent or
`[]`.

**Attributes**, each optional:

- `level` on a heading: 1 to 6, a JSON number written as a whole number, without point or exponent.
  Left out, it is 2.
- `order` on an ordered list, the number its first item shows: a JSON number written as a whole number,
  `-?[0-9]+`, within the signed 64-bit range (`0` and negatives too). Left out, it is 1.

So `"level": 7`, `0`, `"2"`, `2.5`, `2.0`, `2e0` and `null`, and `"order": 1.5`, `1.0`, `"1"`, `true`,
`null` and `9223372036854775808` are 422s. A level or order left out is not filled in: the document is
answered without it, and a reader takes the default, as ProseMirror does.

**Marks** (`Document.php:62`): a mark is a JSON object with `type` and optionally `attrs`, no other
member.

| Mark `type` | `attrs` |
| --- | --- |
| `link` | `href`, required: see "Links" |
| `em`, `strong`, `code` | none |

A mark goes only on an inline node whose parent holds inline nodes (a `paragraph` or a `heading`): never
on the root, a block node, a `list_item`, or a `text` node in a `code_block` (`Document.php:270-316`).
A node holds each mark type at most once (two links included). Marks may come in any order, which is
kept.

**Text** is a JSON string of at least one character, taken and answered **exactly as written**: it is not
stripped, so `"Hello "` before a bold `"world"` keeps its space and a text node of whitespace alone
(`" "`) is text; nothing in it is markup, so `<script>`, `&amp;` and quotes are characters; every
character JSON holds is kept, NUL and the other control characters included.

### Links

An `href` is taken only when it is a JSON string that is not empty, holds no C0 control character
(U+0000 to U+001F) and no U+007F anywhere, and either

1. begins with `http:`, `https:`, `mailto:` or `tel:`, in any letter case; or
2. holds no `:` and no `&` before its first `/`, `?` or `#`, or anywhere where it has none of the three.

Everything else is a 422 (`Document::linkable`, `Document.php:170-184`). The href is judged as written: not
stripped at its ends, no character reference decoded, no percent-escape decoded.

Why: a browser finds an href's scheme in the text before its first `:`, once it has dropped tabs and
line feeds anywhere and control characters and spaces at the start. The rule takes no scheme but the four,
and no text before a colon that some reader could take for one. An `&` there could start a character
reference, which an HTML renderer that writes the href without escaping `&` hands the browser decoded:
`&#106;avascript:` and `javascript&#58;` are `javascript:` to it.

| Refused | Why |
| --- | --- |
| `javascript:alert(1)`, `JAVASCRIPT:`, `JaVaScRiPt:` | a scheme not taken, in any case |
| `data:text/html,...`, `vbscript:`, `file:`, `blob:`, `ftp:`, `x:y` | a scheme not taken |
| ` javascript:`, `\u00a0javascript:`, `\ufeffjavascript:`, `javascript :` | text before a colon that is no scheme taken, a space, no-break space or byte order mark included |
| `java\tscript:`, `java\nscript:`, `\u0000javascript:`, `\u007fjavascript:`, `/docs\n`, `mailto:a@x\r\nBcc:...` | a control character |
| `javascript&#58;alert(1)`, `javascript&colon;`, `&#106;avascript:`, `&#x6A;avascript&#x3A;` | an `&` before the first `/`, `?` or `#` |
| `a&b` | the same, harmless but refused with them |
| `""`, a number, `true`, `null`, a list, an object | not a string, or empty |

Taken: `https://example.test/a?b=c&d=e`, `HTTP://example.test`, `mailto:a@example.test?subject=Hi there`,
`tel:+31 20 123 4567`, `/docs`, `docs/fields`, `fields#text`, `#top`, `#step:2`, `?page=2`, `?a=1&b=2`,
`/search?q=a:b`, `../up`, a protocol-relative `//cdn.example.test/logo.svg` (another host, as `https:`
may name), `javascript%3Aalert(1)` (no colon: a relative path), `https:javascript:alert(1)` (an `https:`
URL), and `" "`.

An href is a URL to put in an attribute, not markup made safe: `https://example.test/" onmouseover="x`
begins `https:` and is taken. See "Rendering" below.

There is no other URL in a document: no image, no embed, no `src` and no `style`. An image goes in a block's
image field, which is no node of the document ("Blocks").

### Writing a document

A create, an update and a global's `PUT` write a rich text field, `content` included, under every rule of
"Create", "The data" (keys, nothing half-written, the order of checks), and these:

| Given | Optional | Required |
| --- | --- | --- |
| left out, where nothing is stored for it yet: a create; a translation or a global's locale added, for a localized field; a global's first write | null | a 422 |
| left out, where something is stored: an update, a translation added for a shared field, a `PUT` | kept | kept |
| `null`, or a string that is blank once stripped (`""`, `"  "`) | null | a 422 |
| a document | checked, stored as written | checked, stored as written |
| any other value | a 422 | a 422 |

Any other value: a string that is not blank, a number, `true`, `false`, a list (`[]` and a list holding
a document included), an object that is not a document (`{}`, `{"type":"paragraph",...}`,
`{"type":"doc"}` with no `content`, `{"type":"Doc",...}`, `{"type":" doc ",...}`).

"Create", "Strings" strips a string that is a field's whole value, so `"  "` given as the document is
null. It never reaches inside a document: no string in one is stripped or made null.

A document outside the schema is a value fault: the create's 422 with `errors` ("Create", "Errors"),
naming the field. A key may also name a place inside the value after a `.` (`content.content.2`); which
place is not part of the contract, and the suite compares the part before the first `.`. Among
others (`RichTextTest.php`, and the suite's "the schema is closed"):

- a node type or mark not listed (`image`, `table`, `script`, `html`, `underline`, `Paragraph`,
  `Strong`), a node or mark with no `type`, a node or mark that is not an object;
- a member not listed (`{"type":"paragraph","onclick":"..."}`, a member beside the root's `type` and
  `content`, `text` on a node that is not text, `{"type":"strong","onclick":"..."}`);
- an attribute the node or mark does not take (`align`, `style`, `lang`, a link's `target`, `title` or
  `onclick`, any attribute of `text`, the root or `strong`), or a value an attribute does not take;
- a member of the wrong JSON type, `null` included;
- nesting the table does not allow: text or a hard break at the root, a paragraph or heading in a
  paragraph, a list item outside a list or not starting with a paragraph, a list holding a paragraph,
  a hard break or paragraph in a code block, anything in a horizontal rule, a hard break or text;
- a `doc`, `blockquote`, `bullet_list`, `ordered_list` or `list_item` holding nothing;
- a text node with no text, an empty one, or one whose `text` is not a string;
- a mark where marks do not go, the same mark twice, a link with no `href` or one not taken.

**The answer** to the write, and every read after it, holds the document **as written**: every node,
member, attribute and mark, in the order given, nothing added (no default filled in), dropped, sorted or
rewritten, text and hrefs unchanged. A large whole number in `order` keeps every digit. The one number
that may be answered otherwise than written is an `order` of `-0`, which is 0: an app that parses numbers
may answer it as `0`.

**No limits** on a document's size or its number of nodes beyond the body's (the owner's decision: as
PHP): every app takes a body of up to 1 MiB, whatever document it holds, and a listing of a type holding
such documents is never a 500.

**How deep.** Every app takes a document nesting up to **100 levels** deep as MySQL's
`JSON_DEPTH` counts them (a scalar, `{}` or `[]` is 1; an object or list one more than the deepest thing
it holds): 47 quotes in each other around a paragraph of text. That is what PHP holds on MySQL, whose
JSON column refuses deeper, with a 422 naming the field ("PHP behaviour not copied"). On PostgreSQL and SQLite PHP reads a
body nesting up to 512 arrays and objects and refuses a deeper one with a 422: it takes 252 quotes in each other, or 252
blocks. The Rust and Go apps take at least that on every database, and more. Deeper than an app takes is refused, a 422 (a draft's
save whose body the app cannot read at all may be the 404 of a body naming no type); it is never a 500, a crash or a
stack overflow. PHP writes a document of 1.9 MB, 18 000 paragraphs, in
1.3 s.

### The empty document

A document holds at least one block node, so `{"type":"doc","content":[]}` is a 422. The document with
no text, as the editor opens one (`Document::empty()`, `Document.php:79-82`), is one paragraph holding
nothing:

```json
{"type":"doc","content":[{"type":"paragraph"}]}
```

It is a document like any other: a required field takes it, and it is stored and answered as written.
**An app never turns a document into null, nor null into a document**: no text where a field is optional
is null, and a write says which it means.

### Reading

A rich text field reads in every payload as it is stored: its document, or null. `depth` changes
nothing in it: a document points at no entry.

**What is stored is a document** only where it is a JSON object whose `type` is the string `"doc"` and
whose `content` is a list, a member named twice read as the last. That is all a read asks of it: one
outside the schema is answered as stored ("Rendering"). Anything else, which only a seed or a database
edited by hand holds, **reads as null and is never a 500**, wherever a stored rich text value is read: an
entry, a listing (where one such row leaves the others as they are), an embedded entry, `GET /path`, a
draft, a global, a taxonomy's term, the `content` of a type that names blocks or not, and a rich text
field in a block's data. So `42`, `"x"`, `true`, `[]`, `""`, text that does not parse, `{}`, `{"a":1}`,
`{"type":"paragraph","content":[]}`, `{"type":"Doc","content":[]}`, `{"type":"doc"}` with no `content`
and `{"type":"doc","content":5}` all read as null. A required field reads as null too. Unspecified: a `content` that is `{}` or an object keyed `0`,
`1`, ... (PHP decodes it as a list), and a string holding a lone surrogate escape (PHP and Rust: null; Go
answers it as stored, except in the content of a type that names blocks). A write is held to "Writing a document" as ever; whether
a later write that leaves such a field out is refused is "Update"'s question. (The content of a type that names blocks reads its blocks'
data as "Blocks" says, relations to a depth among them.) A localized one, `content` among them,
holds a document per locale, and a translation added without it holds null; a shared one holds the same
document in every locale.

### Where and sort

No rich text field is a `where` key or a `sort` key, `content` included (`ContentStore.php:1946-1950`:
"kept as JSON, which is not filtered or sorted on"). Any condition on one, `null` and `!=` included, is a
422, to nobody as to a token, and so is a sort by one in either direction. There is no full-text search.

### Rendering

An app answers documents as data and escapes nothing in them, so a reader that turns one into HTML
must, as PHP's own renderer does (`Document.php:325-354`, `416`):

- escape every text node's text for where it writes it (in HTML text at least `&`, `<` and `>`);
- write an href only as an attribute value in double quotes, escaping at least `&`, `"`, `<` and `>`,
  or set it through a DOM attribute;
- draw only the node types and marks listed here, and nothing for any other: a document stored around
  an app (a seed, a database edited by hand) is answered as stored.

The link rule keeps every answered href a web, mail or phone address or a reference within the site; it
does not make an href safe to write into HTML unescaped.

### Blocks in a document

`block` is a node type of one document alone: the `content` of a type that names blocks, at its root's top
level and inside another block, as "Blocks" says. Anywhere else it is a 422 like any node type not listed:
in a rich text field (one inside a block's data included), in the `content` of a type that names no
blocks, and inside any other node (a paragraph, a quote, a list item) of any document
(`Document.php:247-260`: a block is held only by a doc or another block, and only where the field names
blocks).

### The fixture rich text

`fixtures/seed.json` declares, after the earlier types:

- `essay` (public), which the suite writes as it does `sample`: `lede`, rich text, required and shared,
  beside the implicit `content`. One entry in the seed, `1`, written in `en`, whose `lede` is `42`: no document,
  which no write stores and every read answers as null ("Reading"). The seed command stores it as given.
- `notice` (public global): `body`, rich text, optional and localized. Not written in the seed; the
  suite writes it, so **its first tests need it unwritten**, as `banner`'s do.

Every seeded entry's `content` is null: the seed holds no document.

## Drafts

A **draft** holds changes to an entry or a global that are not live yet: saved, read back and changed
again by those who may write it, then **published**, which writes it live, or **discarded**
(`routes/api.php:34-38`, `ApiController.php:99-129`, `Operations.php:130-159`, `Database/Drafts.php`,
`ContentStore.php:392-701`, `1002-1215`). Everything else in this contract reads and writes what is live:
a draft changes nothing any other route answers until it is published.

```
POST /api/mainstay/drafts
Authorization: Bearer mst_...
Content-Type: application/json

{"type":"sample","entry":7,"data":{"caption":"Bientôt"},"locale":"nl"}
```

| Route | Answer |
| --- | --- |
| `POST /drafts` | `200`, the draft saved ("The draft payload"); or `204` and no body where the save leaves it changing nothing |
| `GET /drafts/{id}?locale=` | `200`, the draft by its own id, read in one locale |
| `GET /drafts?type=&entry=&locale=` | `200`, the draft of entry `entry` of `type`, or of the global `type` with no `entry` |
| `POST /drafts/{id}/publish` | `200`, the entry or global as now live, its payload as a write's answer ("Publishing") |
| `DELETE /drafts/{id}` | `204` and no body: the draft is gone, nothing live changed |

`{id}` is a draft's id, `[0-9]+`; another shape is no route (404, the router's message), as an entry's is.
Every other method on these paths is a 405. No route lists drafts.

**Admin-only** in PHP and not part of this contract: listing the drafts of a type
(`Drafts::all()`, the admin's entry list), previewing changes not saved (`Mainstay::preview()`), giving a
new entry's draft to another account (`Drafts::assign()`, `routes/admin.php:97`), the revisions a publish
files and restoring one (`routes/admin.php:91`, `108`), and restoring from the trash. A publish files a
revision and names its publisher (`published_by`), neither of which the API shows.

### What a draft is of

- **An entry that is live**: one draft per entry, holding its changes in every locale at once. A save
  naming the entry merges into that draft, starting it where there is none.
- **A global**: one draft, as there is one record; it may be started before the global is first written.
- **An entry not published yet**: a draft alone, with no entry, no entry id and no address until it is
  published (PHP: "a never-published entry exists only as a draft"). A type holds any number of them,
  each named by its draft id only. It is no entry of the entry routes: not listed, not counted, not found
  by `where`, never embedded, no id to read it by.
- **A term** has none: a taxonomy's terms are written live only ("Taxonomies").

A draft holds **only what differs from what is live**, in the locale each localized value belongs to.
It is read as what is live now with the draft over it, so a field changed live since the draft was saved
reads, and publishes, as now live where the draft does not hold it. A draft may add a locale the entry or
global is not written in.

### Saving

`POST /drafts` with a JSON body: `type`, the handle; `data`, the fields; and optionally `entry` (an
entry's id), `draft` (a draft's own id) and `locale`.

- **The body** is an update's ("Update", "The body") in every rule, size and strings included (stripped
  at both ends, blank as null; a document's strings never), with `type`, `entry` and `draft` beside
  `data` and `locale`. `type` comes from the body: a body that is not read as JSON (another content
  type, none, not JSON, not an object) names no type, which is the 404 of a handle no type has, and so
  does a body with no `type`; to nobody, the 401 of "Access", "Nobody and what is not public". `type` given as anything but a string is a 422. `entry` and `draft` are
  JSON numbers whose value as written is whole (`7`, `7.0`, `7e0`), as a relation's id is judged;
  anything else (`"7"`, `true`, `1.5`, a list, an object) is a 422. `null` or blank is not given. A whole
  number past the signed 64-bit range is an id nothing has (404). Only the
  body counts: `type`, `entry`, `draft`, `data` or `locale` in the query string of a save is unspecified.
- **A lone surrogate and a member named twice:** a body sent as `application/json` that is a JSON object
  but holds a lone surrogate escape (`"\ud800"`) anywhere, or names one of its own members twice, is a
  422 before `type` is read, to nobody too. `data` naming a field twice is a 422 in its turn (step 8
  below), and a name twice deeper inside a field's value is that field's fault. Inside a member the save
  ignores, it is unspecified. (A lone surrogate in a body that is no JSON object names no type: 404.)
- **Which draft:**
  - `entry` on an entry type: the draft of that entry, which must be there ("Update", "Which entry":
    else a 404; nobody on a private type 401). Created at the first save.
  - `draft`: that draft, which must be there and of `type` (else a 404; nobody on a private type 401),
    of a live entry, an entry not published yet or a global.
  - neither, on a global: its draft. Neither, on an entry type: a **new** draft of an entry not published
    yet, every time; later saves to it name it by `draft`.
  - both: a 422. `entry` on a global: a 422. A taxonomy as `type`: a 422.
- **The locale written** is an update's ("Update", "The locale written"): none (absent, `null`, blank) is
  the default locale, which the entry or global must be written in, or the draft must already add, or the
  save is a 404 writing nothing; a content locale it is not written in is **added** by the draft. A new
  entry's draft takes any content locale, none being the default.
- **What is kept.** Each key given is compared with what is live in the locale written: a value that
  differs is put in the draft, over what it held; a value equal to what is live is taken **out** of the
  draft. A locale the draft adds stays in it with no field. A draft left with no field and no locale
  added is deleted, and the save answers **204** with no body. A new entry's draft keeps every key given.
  Keys not given keep what the draft holds.
- **An added locale written live since**, by a `PATCH` or a global's `PUT`, is no longer added: where the
  draft holds no field in it, it is not in `locales` and a publish writes nothing in it. The draft stays
  until it is published, discarded or a save leaves it changing nothing.
- **What is checked**, at every save, as an update checks it ("Update", "The data"): keys exactly the
  type's field names (any other key a 422 `{"message"}` with no `errors`, reported instead of value
  faults); every value of the field's JSON type and within its constraints (`max`, `min`, the 32-bit
  range, dates and moments in two forms, options in exact case, no NUL); relation targets, terms, images and
  files there unless the live field already holds them ("Relations", "Writing a relation"; "Taxonomies",
  "Writing a terms field"; "Media", "Writing an image or a file"); documents within the closed schema ("Rich text"); a routed type's placeholder values path
  segments, the path itself not until publish ("Paths", "Paths and drafts"). A fault is the create's 422 with
  `errors` keyed by exactly the fields at fault, and nothing is saved.
- **What is not checked: required.** A draft may be incomplete: any field may be left out, `null` or
  blank, a required one too, and a new entry's draft needs no field at all. `required` is checked at
  publish. A required boolean held empty is not refused there: it publishes as `false`.

### The draft payload

```json
{"id":3,"entryId":7,"entry":{"id":7,"type":"sample","locale":"nl", ...},"fields":["rank"],"locales":{"nl":["caption"]},"updatedAt":"2026-12-11T09:12:07Z"}
```

- `id`: the draft's own id, a positive integer, unique among every type's drafts. Nothing else about it
  is specified.
- `entryId`: the id of the entry it changes; `null` for an entry not published yet and for a global.
- `entry`: what publishing it would make live, in the locale read: the payload `GET /entries/{type}/{id}`
  (or `GET /globals/{type}`) answers at depth 1, as a reader who sees the type's internal fields, with each
  field the draft holds over it, below.
- `fields`: the names of the shared fields the draft holds; `locales`: an object keyed by every locale the
  draft holds something in or adds, each the names of the localized fields it holds there (`[]` where it
  only adds the locale). `{}` where it holds none. Order is not part of the contract.
- `updatedAt`: the time of the last save, by the server's clock, to the second.

**`entry`**, by what the draft is of:

- **A live entry or global, in a locale it is written in**: its payload as read now, `id`, `uri`,
  `createdAt` and `updatedAt` the live ones (a save changes no stamp of the entry), each field the draft
  holds in that locale replaced by the draft's value. A relation or terms field the draft holds is read at
  depth 1, as "Relations", "Reading: depth" says, for this reader.
- **A locale the draft adds** to a live entry or global: the shared fields as above, `uri` `null` (an
  entry has no path in a locale it is not written in); of the localized ones, only those the draft holds in
  that locale. The others are **absent**, not null, `title` and
  `content` included: nothing is stored for them yet.
- **An entry not published yet**, or a global never written: no `id`; `uri` (an entry's) `null`;
  `createdAt` and `updatedAt` `null`; `type` and `locale`; and **only the fields the draft holds**, shared
  and of the locale read, every other key absent. A default is not filled in.
- A field the draft holds empty (`null` or blank) where the field is required reads unspecified: absent,
  `null` or the field's empty value (PHP: `""` for text, `0` for a number, `false` for a boolean, `null`
  for rich text, absent for the others).

### Reading

`GET /drafts/{id}?locale=` and `GET /drafts?type=<handle>&entry=<id>&locale=`. `locale` as on `/entries`
("Locales"). `type`, `entry` and `locale` are read from the query string, stripped at both ends; `entry` is a whole number
(`-?[0-9]+`), anything else a 422; it is required for an entry type (else a 422) and refused for a global
(a 422); a taxonomy is a 422 and a handle no type has a 404, to nobody a 401 as a private type is, before
any of these ("Access", "Nobody and what is not public"). `depth` is not taken: a draft is read at
depth 1 (sending one is unspecified; the suite sends none).

A 404:

- a draft id that is not there: never saved, published, discarded, or emptied by a save (`GET /drafts/{id}`);
- an entry that has no draft, or is not there or is trashed (`GET /drafts?...`);
- a draft whose entry is **trashed**: it stays stored and every draft route answers 404 for it,
  `GET /drafts/{id}`, a save to it, its publish and its discard, until the entry is restored (admin-only);
- a locale the draft has nothing in: neither one the entry or global is written in, nor one the draft
  adds. A new entry's draft is read only in the locales it adds.

### Publishing

`POST /drafts/{id}/publish`. No body and no query parameter is read.

- **Each locale the draft holds is written** as an update writes it ("Update"), the shared fields with
  the first: a locale the entry or global is written in is updated with the fields the draft holds there;
  a locale the draft adds is added, each localized field it does not hold taking what a create gives it (its
  `default`, `false` for a required boolean, null where optional, else a 422 naming it); a draft holding
  shared fields only writes them in the first content locale the entry is written in. **An entry not
  published yet is created** in the first locale it holds, in content locale order, then translated into
  each other, as a create and updates would; a **global never written** is written as its first `PUT`.
- **Only the fields the draft holds are written.** A field changed live since the save and not held by
  the draft keeps its live value; one changed in both is the draft's. Values are judged at publish by
  every rule of "Create", "Each field" and "Update", "The data", **`required` included**: a required field
  that is no boolean and that the draft holds empty, or a locale added without its `title`, is the create's
  422 with `errors`. A required **boolean** the draft holds `null` or blank is published `false`, as "Create",
  "Each field" and "Update" turn `null` into `false`; it is never the reason for a refusal. A
  relation reference, term, image or file the live field already holds is not checked again; any other must be there
  at publish, so one trashed since the save is a 422 naming the field. A routed type's paths are built and
  judged as the write's ("Paths", "Paths and drafts").
- **The answer** is `200` (a created entry too), the payload as the write's answer: the entry or global as
  `GET` reads it in the **first locale written** (the first the draft holds, in content locale order; for
  shared fields only, the first the entry is written in), at depth 1, with internal fields only where the
  publisher sees them ("Access"). `updatedAt` is the time of the publish, for the whole entry or global,
  every publish setting it, even one whose values equal what is live by then; `createdAt` stays, and is the
  same moment for an entry or global the publish creates. A created entry gets a new `id` and is **owned
  by the account that started the draft**, whoever publishes it ("Update", "Ownership").
- Terms fields are replaced whole by the list the draft holds; relations hold what the draft holds; rich
  text is the document as saved; localized values go to the locale they were saved in; nothing the draft
  does not hold changes.
- **The draft is gone** once published: every draft route answers 404 for its id, and the next save
  naming the entry starts another.
- **Nothing is half-written.** A publish refused with any status writes nothing live, in no locale, and
  keeps the draft as it was.
- **A refusal repeats nothing the draft holds.** No value of the draft, the id of a relation or term target
  included, appears anywhere in the body of a refused publish, `message` or `errors`: a caller who may
  publish may not be one who may read the draft. `errors` is keyed by field.

### Discarding

`DELETE /drafts/{id}`: `204`, no body. The draft is gone (every draft route answers 404 for its id) and
nothing live changes. No body and no query parameter is read.

### Who may

Nobody: **401** with `WWW-Authenticate: Bearer` on every draft route, a public type's draft included,
wherever a draft is there to be refused. A token: its account, through the token, must hold each
capability below, each judged by rules 1 to 3 of "What each caller reads" with `own` = `<verb>_<plural>`
and `every` = `<verb>_entries` (of a global `<verb>_<handle>` and `<verb>_globals`); otherwise **403**
`{"message"}`, without `WWW-Authenticate`.

| Step | Draft of a live entry | Draft of an entry not published yet | Draft of a global |
| --- | --- | --- | --- |
| save (`POST /drafts`), read (`GET`), discard (`DELETE`) | `edit`, `edit_published`, and `edit_others` unless the entry is the account's own | `edit` for the first save; after it `edit`, and `edit_others` unless the account started the draft | `edit` |
| publish | `publish`, and `edit_others` unless the entry is the account's own | `publish`, and `edit_others` unless the account started the draft | `publish` |

- A draft of a live entry is the **entry's**, whoever saved it: whose it is is asked of the entry's owner
  ("Update", "Ownership"), and every account that may draft the entry saves into, reads, discards and
  publishes the same draft. A new entry's draft is the account's that started it, and every token of that
  account shares it. An entry without an owner, a seeded one, is someone else's to every account.
- `publish` without `edit` publishes and does not read: such a token is refused the draft's `GET` and gets
  the published payload without internal fields. A draft holding an **internal field** is published only
  by a caller who sees that type's internal fields (`edit`): anyone else is refused **403**, nothing written,
  whatever the value (`ContentStore.php:640-643`).
- `delete` is not asked, by a discard or anything here; `create` and `publish` are not asked by a save.
  A writer who may `edit` and not `publish` works through drafts: it saves and reads its own, and someone
  who may publish puts them live.
- **Whatever a draft holds reaches no caller who may not save it**: the draft routes answer it only to a
  caller holding the save capabilities above, publish answers only what is live by then, and every other
  route answers what is live alone (below). Every caller who may read a draft sees the type's internal
  fields, since saving needs `edit`.

Where a draft is **not there**, the answer is the 404, to every caller nobody included: a draft id never
saved or gone. So whether a draft id is taken is not hidden (ids are counted, as entries' are); what a
draft holds is. Where a draft is there and the caller may not reach it, the answer is the 401 or 403 above,
whether or not it holds anything in the locale asked. `GET /drafts?type=&entry=` asks the caller before it
looks for the draft: a caller who may not reach it is refused whether or not the entry has one.

### Order of checks

`POST /drafts`:

1. A bearer token that is not stored: 401.
2. A body past 1 MiB: 413, from the Rust and Go apps, before anything reads it: to nobody too, whatever it
   names or holds.
3. A JSON object holding a lone surrogate or naming a member of its own twice: 422.
4. The type: none given, a body not read as JSON, a handle no type has: 404. To nobody, any of these and a
   private type of any shape: 401, the same answer for each ("Access", "Nobody and what is not public"). Then
   the shape of what names the draft, 422, before anything is looked for: `type` not a string, a taxonomy,
   `entry` or `draft` not a whole number, both given, `entry` on a global.
5. The entry or draft named is not there ("Which draft" above): 404; nobody on a private type 401.
6. Nobody: 401. A token without the capabilities: 403. Before any further look at the body.
7. No locale named, and the entry or global not written in the default locale nor the draft adding it:
   404. The body names a locale as under "Update", "Order of checks", step 4.
8. `data`, `locale`, the keys, then every value: 422.

`GET /drafts/{id}`, `POST /drafts/{id}/publish`, `DELETE /drafts/{id}`: 1. a token not stored, 401; 2.
the draft not there, 404 to everyone; 3. its entry trashed, 404 (nobody on a private type 401); 4.
nobody 401, a token without the capabilities 403; 5. reading: a bad `locale`, 422, then nothing in the
locale, 404; publishing: the values, 422. `GET /drafts?type=&entry=`: 401 for a token not stored; the type
(404; to nobody 401 for a private type or none, as in step 4); a taxonomy, `entry` missing on an entry type, given for a global or not a whole number (422); the
entry not there (404, nobody on a private type 401); nobody 401, a token without the capabilities 403; a bad
`locale` (422); no draft, or nothing in the locale, 404.

So a fault in the shape of `type`, `entry` or `draft` is answered before a missing entry or draft, and a
bad `locale` only once the caller may reach what it asks for. PHP judges `entry`, `draft`, a taxonomy and
`locale` first (after the type, which refuses nobody a private one), and so answers a bad `locale` to nobody
on a public type too; the suite does not test that case. Among the
422s of one step, which is reported first is unspecified, except that an unknown key is reported instead of
value faults.

### What else sees a draft: nothing

Until it is published, a draft changes nothing any other route of this contract answers, to any caller,
nobody and the token that saved it included: `GET /entries/{type}/{id}` and listings read the live entry;
`where` and `sort` compare live values and `total` counts live entries; an entry embedding another at any
depth embeds it as live; a terms `where` finds entries by the live list; `GET /globals/{type}` reads the
live global, a 404 until its first publish. An entry not published yet is in none of them. An update
(`PATCH`) or a global's `PUT` writes live, leaves the draft as it is, and the draft then reads over the new
live values. A delete trashes the entry and leaves its draft stored and unreachable.

### Concurrent saves and publishes

What every app guarantees, as PHP does (`ContentStore.php:458-520`, `634-656`: the draft row read with a
lock; the unique index on `(site, type, entry)`):

- Saves racing on one draft (by `entry`, by `draft`, a global's, the first save of an entry's included) make
  **one** draft, every save answered 200, and keep every key each gave, the last written where two gave the
  same key.
- Publishes racing on one draft: exactly one is answered 200 and writes it; the others are 404. An entry
  not published yet is created **once**.
- A save naming the draft by `draft`, racing its publish: answered 200 with its change merged before the
  publish, which then writes it live; or 404, the draft being gone. A save naming the entry may also start
  a new draft after the publish.
- A discard racing a publish: the draft is gone after both; the publish answered 200 wrote it live, one
  answered 404 wrote nothing.
- A publish racing a delete of its entry is answered as if it came before the delete (200) or after it
  (404); it never brings a trashed entry back.
- None of this is ever a 500, on any database.

### No limits

None on a draft's size, its fields or the number of drafts, beyond the body's 1 MiB per save (the owner's
decision: as PHP).

### The fixture drafts

The suite saves, publishes and discards drafts of `sample`, `link`, `card` and `essay` entries it
creates, and of the seeded `memo` and `article` entries only as callers who are refused. `fixtures/seed.json`
adds:

- `ticker` (public global): `headline` (text, required, localized), `code` (text, optional) and `secret`
  (text, internal). Not written in the seed, and **its first tests need it without a draft and unwritten**:
  the suite drafts and publishes it.
- Tokens of `writer@example.test` (role `sample_writer`): `writer_drafter` (`edit_samples`,
  `edit_published_samples`: drafts, never publishes) and `writer_publish_only` (`publish_samples`:
  publishes, never reads a draft).
- Tokens of `admin@example.test`: `admin_ticker_edit` (`edit_ticker`) and `admin_ticker_publish`
  (`publish_ticker`).

With the earlier `writer`, `writer_edit_only`, `admin_samples` (no `*_others`) and `admin` they cover
every row of "Who may".

## Paths

A type may declare a **route**: a pattern its entries' paths are built from, one per content locale. An
entry of a routed type answers to one path in each locale it is written in, `uri` in its payload, and
`GET /path` finds it there. Read off PHP's site plugin (`packages/site/src`, cited `site/` below:
`Route.php`, `Patterns.php`, `UriPaths.php`, `Addresses.php`) and what the CMS asks of it
(`Database/Paths.php`, `ContentStore.php`). In the Rust and Go apps paths are a plain module of the app,
not a plugin (the owner's decision); there is no seam for a plugin to give entries paths another way.

```
GET /api/mainstay/path?uri=/news/hello&locale=en
```

**Not in this contract.** Admin-only in PHP: choosing the site's **front page**, the entry served at `/`
(its `uri` then reads `/` in every locale, its pattern's path is free for another entry, and trashing it is
a 422 naming `front`, `site/UriPaths.php:244-301`); **restoring** from the trash, the one place PHP adds
`-2`, `-3` to a slug whose path was taken meanwhile (`site/UriPaths.php:120-196`, `ContentStore.php:821-863`);
the form's slug field (`site/Patterns.php:132-143`) and the site's dashboard widget. Blade rendering only:
the public page at a path, rendered in the entry's view by the plugin's catch-all route, with its `301` from a
path ending in `/` to the path without (`site/RenderController.php`), an entry's full link with its locale's
prefix or host (`Entry::url()`, `site/Addresses.php:54-65`), and `template`. The API serves no redirect and
renders no page. PHP without the site plugin gives entries no paths at all (`Database/NoPaths.php`): every
`uri` is null, `routed` is false and `GET /path` finds nothing.

### Declaring a route

A type declares `route` ("Declaring a type"): one pattern for every content locale, or an object holding one
pattern per content locale, keyed by exactly the content locales (`site/Route.php`, `site/Patterns.php:41-101`,
PHP's `#[Route('/blog/{slug}')]` or `#[Route(['en' => '/blog/{slug}', 'nl' => '/nieuws/{slug}'])]`). A type
with none has no paths. A pattern is `/`, or one or more segments, each after its `/`, with no trailing `/`;
a segment is a lowercase slug, `[a-z0-9]+(?:-[a-z0-9]+)*`, or one placeholder `{field}` naming a field of the
type (`site/Patterns.php:147-174`). A placeholder's field is:

- `text`, `textarea` or `select` (a path is built from strings), `title` included;
- required (there is always something to build the path from);
- not internal (a path is published);
- for a `select`, one whose every option is a lowercase slug.

Refused too, as the declaration is: a pattern map naming a locale that is no content locale or leaving one
out, and a pattern every path of which a locale would put where something else answers it ("What a path may
not be": `/nl/{slug}` in `en`, `/admin/{slug}` in PHP). PHP refuses these when the type is first used; the Rust
and Go apps at start and in `mainstay:sync`. A global declares no route. A taxonomy is an entry type and
may declare one, its terms then having paths as entries do; the fixture's taxonomies declare none.

A pattern does not hold its locale's prefix ("Where each locale is served"). Two types may declare the same
pattern: their paths are one namespace per locale, so an entry of one may take a path an entry of the other
wants.

### Where each locale is served

Each content locale is served under a base: `en`, the default, at the root and `nl` under `/nl` (PHP's
`mainstay.locales`, `['en' => '/', 'nl' => '/nl']` in the reference app; `site/Addresses.php:29-45`, where a
locale may also have a host, which the fixture's have not). A request's locale is that of the longest prefix
it lies under, whole segments compared: `/nl/x` is Dutch, `/nlx` and `/x` English. A path, `uri`, is the
path **within** its locale, prefix taken off: the Dutch page at `/nl/news/pagina/hello` has `uri`
`/news/pagina/hello`. Nothing in the API shows a prefix.

### Building a path

An entry's path in a locale is its locale's pattern with each placeholder replaced by the field's value: a
shared field's value, or a localized field's in that locale (`site/Patterns.php:122-129`). A pattern without
placeholders builds the same path for every entry, so a type with one holds at most one entry per locale.
Paths are built by every write that puts an entry live, for **every** locale it is written in, not only the
one written (`site/UriPaths.php:84-118`):

- a create builds the path of the locale it writes;
- an update builds every locale's again, so a shared field in a pattern moves the paths of all, and a
  localized one moves only its own locale's; a translation added gets its locale's path; an update that
  changes no placeholder leaves every path as it was;
- a publish builds them as the create or updates it amounts to ("Drafts", "Publishing");
- a trash gives every path of the entry back **at once**: `GET /path` finds nothing there, and another entry
  may take it in the next request (`site/UriPaths.php:199-202`, `ContentStore.php:296-312`).

A path left behind is free at once: the path an update moves an entry off can be taken by the next write.
What a write refuses changes no path ("Nothing is half-written").

A publish judges and takes only the paths its values end at. The path a locale would have between two of
its per-locale writes, a shared field written and a localized one not yet, is nobody's: another entry
holding it refuses nothing ("PHP behaviour not copied", 114).

### Entries without a path

An entry of a routed type can lack its path in a locale it is written in: it was there before its type
declared the route, and its path there cannot be built (a stored value that is no path segment, or a path
that is taken, too long or answered by something else). It reads `uri` `null` there, and `GET /path` finds
it at none.

- `mainstay:sync` builds every path such entries lack and can have, the lowest id first where two want one,
  warns about the rest, and succeeds.
- A later write (an update or a publish) builds them as any write does, and where a locale's path still
  cannot be had, is refused (the 422 of "What a path may not be") only if it **adds that locale**, or
  **names a field that locale's path is built from** (a shared one, or a localized one written in that
  locale). Otherwise it succeeds and leaves the path unbuilt. Holding every write to every locale's path
  would leave two locales that both lack one impossible to put right one at a time.
- A locale that has a path is held to having one: rules 1 to 4 refuse whatever write would break it.

PHP builds no path outside a write ("PHP behaviour not copied", 115).

### What a path may not be

A write is refused with the create's 422, `errors` keyed as below, and writes nothing, where:

1. **A placeholder's value is no path segment.** Every value a write gives a placeholder field must be a
   lowercase slug, `[a-z0-9]+(?:-[a-z0-9]+)*` on the whole string once stripped (strings are stripped as
   always, "Create", "Strings"): `Hello`, `hello world`, `a--b`, `-a`, `a-`, `a_b`, `a.b`, `a/b` and `é` are
   refused; `" hello "` is `hello`; `2026-a-1` is taken (`site/UriPaths.php:40-50`, `site/Route.php:24-27`).
   Judged with the field's other rules, keyed by **that field** alone, and at a draft's save too.
2. **Another entry holds the path in that locale**, of this type or any other: the path is never suffixed or
   moved, the write is refused (`site/UriPaths.php:96-117`, the unique index on site, locale and path).
3. **The path is longer than 255 characters** (`site/UriPaths.php:325-329`).
4. **Something else answers the path in its locale** (`site/UriPaths.php:331-337`, `site/Addresses.php:79-96`):
   another locale, whose prefix the full path runs into (`en` `/nl/x`: a request for `/nl/x` reaches Dutch);
   or the app itself. Every app refuses every path under the API's prefix, whether a route takes it or not:
   with the API under `/api/mainstay` and English at the root, `en` `/api/mainstay` and `/api/mainstay/x`
   are refused, while `nl` `/api/pagina/mainstay`, served at `/nl/api/pagina/mainstay`, is not. Beyond that
   an app refuses what its own router answers `GET` at, and **which other routes an app has is its own**:
   PHP, every route it names `mainstay.*`, among them its admin under `/admin` (a host's own routes do not
   count); the Rust app, its health check `/up`; the Go app, `/up` and every path under `/storage`, where
   its framework serves its disks. So `en` `/storage/x` is a path in PHP and Rust and refused by Go. The Rust
   and Go apps also refuse `/media` and every path under it, the media route's; PHP takes them, as its media
   route answers only a file name, which holds a `.` that no path does. The suite tests no path only one app
   refuses.

2 to 4 are judged for every locale the write builds a path in, so an update of the default locale is refused
for a path its shared field would build in another locale. They are keyed by **every field the type's patterns
name**, in any locale, whichever is at fault (`site/Patterns.php:106-118`): `section` and `slug` for the fixture's
`page`, and **`uri`** for a pattern without placeholders, the one key there that names no field.

**Order.** 2 to 4 are judged only once the write has no other fault: a value fault elsewhere in the body is
reported instead (`ContentStore.php:2431-2481`, the paths built in the write's transaction after validation).
Which of 2 to 4 is reported where several hold is unspecified. A refusal's message may name the path to a
caller who may read the type (PHP does, `The path /news/hello is already taken in en.`); a draft's publish names
nothing the draft holds, its path included ("Drafts", "Publishing").

### Reading uri

`uri` in an entry's payload ("The entry payload") is its path in the locale read: the same in a create's,
an update's and a publish's answer, a read by id, a listing, an embedded entry ("Relations", "Reading: depth")
and `GET /path` (`ContentStore.php:1574-1585`, one lookup for a page of rows). It is `null` for an entry of a
type with no route, and for an entry of a routed type in a locale where it has no path ("Entries without a
path"); every entry written through this API since its type declared the route has one in every locale it
is written in. A global's payload has no `uri` key. In a draft's `entry`, `uri` is the **live** path in the locale read, whatever the
draft's values would build, and `null` for an entry not published yet and for a locale the draft adds
(`ContentStore.php:1117-1125`): a draft claims no path until it is published ("Paths and drafts").

`uri` is no field: it is no key of `where` or `sort` (422, as before, `ContentStore.php:1926-1951`) and no key a
write takes (422, unknown key, "Create", "The data"). A routed type's description says `"routed":true`; its
`input` is unchanged and does not express rule 1.

### GET /path

`GET /path?uri=&locale=&depth=` answers the entry at a path in a locale: `200` and its payload, exactly as
`GET /entries/{type}/{id}` with the same `locale` and `depth` answers the same caller (`routes/api.php:23`,
`ApiController.php:69-72`, `Operations.php:96-101`, `ContentStore.php:190-210`).

- `uri` is the path within the locale, as `uri` reads; percent-encoded in the query (`%2F` is `/`) and stripped
  at both ends as every query value. It matches **exactly**: `/news/hello/`, `news/hello`, `/News/hello`,
  `/news//hello`, `/news/hello?x=1` and the Dutch `/nl/news/pagina/hello` (prefix included) find nothing.
  Absent, empty or blank, a list (`uri[]=`), a value that is not valid UTF-8 (`%ff`), and any value no
  entry's path is, are a 404. `/` is a path like any other: without a front page it is held only by an entry
  of a type whose pattern is `/`, and is a 404 where there is none. No path is looked up any other way
  (`site/UriPaths.php:224-233`).
- **The query** is read as PHP reads it, and is never a 422 for its shape: pairs are split on `&` alone,
  `;` is a character like any other, and a `%` that starts no escape is itself (`uri=/a;b` and `uri=/a%zz`
  find nothing; `x=;` and `x=%zz` are ignored). Of a parameter given twice the last stands, and `uri` given
  as a list after it (`uri=/a&uri[]=b`) is a list.
- `locale` as on `/entries` ("Locales"): absent or empty is the default; anything that is no content locale is a
  422. A path is found only in its own locale: the English path asked in Dutch finds nothing, and an entry not
  written in the locale has no path there.
- `depth` as on `/entries` ("Relations", "Reading: depth"): at most 1 for nobody and 3 for a token, a bad or
  too deep one a 422.
- **Who.** A bearer token that is not stored is the 401 of every route. Otherwise there is **no 401 and no
  403**: an entry the caller may not read, a private type's to nobody, is a **404**, the same as nothing there,
  since the caller named a path and not a type, and a refusal would tell it the path is taken
  (`ContentStore.php:194-205`). A token reads every routed type's entries.
- **Order.** A token not stored, 401; a bad `locale` or `depth`, 422; then the lookup, 404 or 200. Which of a
  `locale` and a `depth` fault is reported is unspecified.
- Every other method is a 405. A trashed entry has no path ("Building a path"), so it is a 404.

### Paths and drafts

A draft claims no path ("Drafts"). A save checks rule 1 for each placeholder value it is given, as it checks the
field's other rules, and nothing else of the path: a draft may hold a value whose path another entry holds, or
one longer than 255 characters. Its publish builds every path as the write it amounts to and judges 2 to 4 then:
refused, it is the publish's 422 keyed by the fields the patterns name, writing nothing and keeping the draft
("Drafts", "Publishing"). Until then the path the draft would build is free for any write, and the entry keeps
its live path. A publish that creates an entry gives it its paths then.

### Concurrent writes and paths

What every app guarantees, as PHP does (the unique index decides, not a look beforehand, `site/UriPaths.php:96-117`):

- Writes racing for one path in one locale, creates, updates, translations or publishes, of one type or several:
  exactly one takes it, answered as it would be alone; every other is the 422 of a taken path, writing nothing.
- A write racing a trash of the entry holding the path is answered as if it came before the trash (the 422) or
  after it (the path taken).
- None of this is ever a 500, on any database.

### No limits

None on paths beyond those above (255 characters, the field's own `max`), as PHP (the owner's decision).

### The fixture paths

`fixtures/seed.json` declares, after the earlier types, two routed types the suite writes and the seed leaves
empty (a seed command stores no paths; none of its entries is of a routed type):

- `page` (public): `section` (text, required), `slug` (text, required, localized) and `parent` (a relation to
  one `page`, optional). Route `{"en":"/{section}/{slug}","nl":"/{section}/pagina/{slug}"}`: a shared and a
  localized placeholder, and a Dutch segment of its own.
- `brief` (private, no declared fields): route `/news/about`, without placeholders, which a `page` of section
  `news` and slug `about` collides with.

Every earlier type declares no route, so every seeded entry still reads `uri` `null`. The suite needs no
new tokens: `admin` writes, and nobody and `admin` read.

## Media

The **media library** holds images and documents, each once, by the hash of its bytes. A type points at them
with **image** and **file** fields; a read answers each with what a reader needs to show or link it, and the
**media route** serves the files themselves (`Media/Library.php`, `Content/Media.php`, `Fields/Image.php`,
`Fields/File.php`, `Media/Size.php`, `Http/MediaFileController.php`, `routes/media.php`).

**Not in this contract.** Admin-only or code-only in PHP: uploading (`Library::upload()`, the admin's media
screen, `routes/admin.php:39-46`), changing an item's alt text, focal point, title, description or visibility,
trashing, restoring and deleting it for good, listing the library, the capabilities that guard all of that
(`upload_media`, `edit_others_media`, `Policies/MediaPolicy.php`), `mainstay:media:reprocess` and
`mainstay:media:move`, the admin's own 640-wide preview copy, and a signed-in editor's session reaching a
restricted or trashed file at the public route (`MediaPolicy.php:23-30`, `Http/EditorSession.php`). Blade only:
`Media::picture()`, `url()`, `temporaryUrl()`, `srcset`. Images in blocks are under "Blocks"; how `/schema`
describes an image or file, under "Schema". **No route of this contract uploads, changes, lists or trashes media**: the
suite reads what the seed put there ("Seeding media").

### The library

Each item has (`Library.php:146-164`, the `mainstay_media` table):

- `id`: a positive integer, unique in the library (not per type). Nothing else about it is specified.
- **kind**: an image or a document. An **image** is a JPEG, PNG, GIF or WebP file, judged by its bytes, never its
  name (`Library.php:58`, `504-524`). A **document** is one of the kinds below, judged by its extension and its bytes
  together (`Media/Documents.php:32-46`, `96-108`; "What a document's bytes are"). Nothing a browser would run is
  either: no HTML, SVG, script.
- **hash**: the SHA-256 of the file's bytes as uploaded, 64 lowercase hex characters, unique in the library,
  trashed items included (`Library.php:120-124`). Every file the route serves is named by it.
- **type**: the media type stored and served: for a document, its kind's in the table below; for an image, the
  type of its original (`image/jpeg`, `image/png`, `image/gif`, `image/webp`), which nothing in this contract shows.
- **name**: the file's name as uploaded, with no path, no control characters, `/` or `\`, trimmed, at most
  255 characters, `file` where nothing is left (`Library.php:491-496`).
- **bytes**: the size of the file as uploaded.
- **width** and **height** of an image, in pixels, **upright**: a JPEG whose EXIF orientation turns it (2 to 8)
  is measured, cropped and copied turned (`Library.php:550-559`, spatie's `loadFile()`). Whether a PNG's or
  WebP's EXIF orientation is applied is unspecified (PHP reads EXIF of JPEG only; the fixture has none).
- **focal** point of an image: `[x, y]`, whole percentages from 0 to 100 across and down, `[50, 50]` unless set
  (`Library.php:97`, `456`).
- **alt** text of an image, a string per content locale, every locale given; `""` marks it decorative
  (`Library.php:450-467`).
- **title** and **description** of a document, a string per content locale or none, at most 255 and 2000
  characters (`Library.php:470-481`).
- **visibility**: `public` or `restricted` (`Content/Media.php:30-32`).
- whether it is **trashed**. A trashed item keeps its files and its hash; to every route of this contract it is as
  if it were not there ("Missing media").

| Extension | Type stored and served |
| --- | --- |
| `pdf` | `application/pdf` |
| `doc` | `application/msword` |
| `docx` | `application/vnd.openxmlformats-officedocument.wordprocessingml.document` |
| `xls` | `application/vnd.ms-excel` |
| `xlsx` | `application/vnd.openxmlformats-officedocument.spreadsheetml.sheet` |
| `ppt` | `application/vnd.ms-powerpoint` |
| `pptx` | `application/vnd.openxmlformats-officedocument.presentationml.presentation` |
| `odt` | `application/vnd.oasis.opendocument.text` |
| `ods` | `application/vnd.oasis.opendocument.spreadsheet` |
| `odp` | `application/vnd.oasis.opendocument.presentation` |
| `txt` | `text/plain` |
| `csv` | `text/csv` |
| `zip` | `application/zip` |

#### What a document's bytes are

The extension is the name's last, in any case; the bytes decide with it. An image's bytes make an image whatever
the name.

| Extensions | The bytes |
| --- | --- |
| `pdf` | begin `%PDF-` |
| `doc`, `xls`, `ppt` | begin `D0 CF 11 E0 A1 B1 1A E1` |
| `docx`, `xlsx`, `pptx` | begin `PK 03 04`, and the last 512 KiB hold `[Content_Types].xml` and `word/`, `xl/` or `ppt/` |
| `odt`, `ods`, `odp` | begin `PK 03 04`, hold `mimetype` at byte 30, the type of the table above right after it, then `PK` |
| `zip` | begin `PK 03 04`, or `PK 05 06` (an empty one) |
| `txt`, `csv` | two or more, none of them `00`-`06`, `0E`-`1A` or `1C`-`1F`, and the first after a UTF-8 byte order mark and ASCII whitespace is not `<` |

A text needs no encoding: UTF-8, Latin-1 and Windows-1252 are all taken; UTF-16, full of NUL, is not.

PHP judges by what libmagic sniffs (`Documents.php:96-108`), and agrees on the files these rules are for: a real
document of each kind, a plain text or CSV, and as refusals binary bytes, one byte or none, and HTML, SVG or XML.
Where it differs, which is unspecified for the contract and reachable only by PHP's upload: PHP also refuses a
text libmagic names as another type (JSON, a script by its `#!` or its source, HTML further down), and takes a
text beginning `<` that it does not name, a UTF-16 one, a `pdf` with bytes before `%PDF-`, and by its sniffed
type alone an OOXML file; it refuses a `doc`, `xls` or `ppt` it names as another of them, and a `zip` that it
names as an Office file.

An image's **original**, the file as uploaded, is kept and **never served** to anyone, by any route: a camera's
carries EXIF, GPS included (`Library.php:38-42`, `MediaFileController.php:97-104`). What is served of an image is
its **copies**, re-encoded without any metadata. A document is served as it was uploaded, byte for byte.

### Declaring an image or a file field

A field of `type: "image"` declares, beside `name`, `required` and optionally `localized` and `internal` as every
field does ("Declaring a type"), `sizes`: an object naming each size the field is shown at, at least one
(`Image.php:32-52`, `Size.php:33-46`):

- `[width]`: scaled to that width, its shape kept;
- `[width, height]`: cut to that shape around the focal point, then scaled to it.

Widths and heights are whole numbers of at least 1. A size's name holds no `@`, which the payload keeps for a
size's fractions. A field of `type: "file"` declares `accept`, the extensions it takes, out of the table above; left
out, every one (`File.php:33-45`; PHP's `mainstay.media.documents`, which narrows the table, is every one in the
reference app). Neither declares a `default`, `min` or `max`. Either may sit on an entry type, a taxonomy or a
global. An image field never holds a document and a file field never an image.

In the type description (`input`), the fragment of both is `{"type":["integer","null"]}`, **whether or not the
field is required**: PHP's property must be nullable, null being no item chosen, and the schema follows it
(`Image.php:54-67`, `126-129`, `Field.php:334-355`), as a relation to one does. Sizes and accepted extensions are
not in it.

### Sizes and copies

Every image is copied at every size any image field of any type or block declares, and at each size's **fractions**, in
**both formats**, AVIF and WebP, an upload not knowing which field it is for (`Library.php:416-447`). Two fields
declaring the same size share its copies. An app writes a copy when the image is stored or when it is first asked
for; either way, every copy a payload names is served.

**Fractions** (`Size.php:60-71`): a size of width `w` (and height `h`) has a half, named `<name>@0.5`, of width
`floor(w / 2)` (and height `max(1, floor(h / 2))`), and a quarter, `<name>@0.25`, of `floor(w / 4)` (and
`max(1, floor(h / 4))`), each only where its width is at least 150, and the quarter only where the half is there.

**What a copy is cut from** (`Size.php:86-104`), for an upright original of `W` by `H` with focal point `(fx, fy)`:

- a size that only scales: the whole original;
- a size `w` by `h` that crops: the largest region of its shape inside the original, as near centred on the focal
  point as the edges allow. Where `W * h > H * w` (the original is wider than the shape), the region is
  `cw = max(1, min(W, round(H * w / h)))` wide and `ch = H` high; otherwise `cw = W` and
  `ch = max(1, min(H, round(W * h / w)))`. Its left edge is `clamp(round(W * fx / 100 - cw / 2), 0, W - cw)` and its
  top `clamp(round(H * fy / 100 - ch / 2), 0, H - ch)`.

`round` is to the nearest whole number, half away from zero (PHP's `round`); `/` is exact division.

**What a copy measures** (`Size.php:114-127`): the region's own size where it fits within the size (`cw <= w`, and
`ch <= h` for a size that crops), so **nothing is enlarged** and an original smaller than a size is copied at its own
size, in the shape asked for. Otherwise `w` by `h` for a size that crops, and `w` by `max(1, round(ch * w / cw))` for
one that only scales.

**A copy's name** (`Size.php:136-139`): `<hash>-<w>.<format>` for a size that only scales and
`<hash>-<w>x<h>-<fx>-<fy>.<format>` for one that crops, `w` and `h` the size's (or fraction's) own, not what the copy
measures, `format` `avif` or `webp`. Everything a copy is made of is in its name, so a name never changes what it
serves.

The bytes of a copy are each app's own: its resampling, its encoder and its quality. What every app's copies share,
and the suite compares: which copies exist and their names; the format each is in, by its bytes and its
`Content-Type`; the width and height its bytes decode to, which are the payload's; the region it was cut from (the
suite tells a copy cut from the flat half of an image from one cut from its noisy half); that it holds no EXIF, XMP
or other metadata of the original; and transparency, which both formats keep, where the original has it (not
tested). An animated GIF or WebP is copied from its first frame (PHP's GD; not tested).

### Reading an image

An image field reads, in every payload, as the image (`Image.php:134-137`, `Media.php:219-232`, `258-264`):

```json
{"id":11,"alt":"Grey beside noise","focal":[0,50],"sizes":{
  "wide":{"src":"https://example.test/media/fed5...244a-300.webp","avif":"https://example.test/media/fed5...244a-300.avif","webp":"https://example.test/media/fed5...244a-300.webp","width":300,"height":150},
  "wide@0.5":{...}}}
```

- `id`: the item's.
- `alt`: its alt text in the locale read, `""` where decorative; `null` where it has none in that locale (no seeded
  image).
- `focal`: its focal point, `[x, y]`.
- `sizes`: an object holding every size the **field** declares and each of its fractions, by name, and nothing else:
  the same image read through another field shows that field's sizes. Each is `{src, avif, webp, width, height}`:
  the address of the copy in AVIF and in WebP, `src` the WebP's (the format every browser reads), and the width and
  height the copy measures.

The addresses are absolute URLs on the scheme and host the request came to, as "The media route" says: for a
**public** image, its copy at the public route; for a **restricted** one, at the signed route, signed to expire. So a
caller with a token who may read the entry may show the image, a restricted one for an hour. A **restricted** image
read by a caller **without a token** is its id alone, as "Access" says. An image reads whole at every
`depth`, `0` included, in embedded payloads and drafts too: it is no relation (`ContentStore.php:1506`, loaded
before the depth is looked at). A localized image field holds one id per locale, as any localized field.

### Reading a file

A file field reads as the document (`File.php:126-129`, `Media.php:236-249`):

```json
{"id":21,"name":"Brochüre 2026.pdf","type":"application/pdf","bytes":193,"title":"Brochure","description":"What we do","visibility":"public","url":"https://example.test/media/d009...d06f.pdf"}
```

`name`, `type` and `bytes` as the library holds them; `title` and `description` in the locale read, `null` where it
has none there; `visibility`; and `url`, where it downloads: at the public route for a public document, at the signed
route, signed to expire, for a restricted one. A **restricted** document read by a caller **without a token** is its id
alone ("Access").

### Missing media

An image or file field holding the id of an item that is **trashed**, or that the library **does not hold**, reads
as that **id alone**, a JSON integer, to every caller and at every depth (`Image.php:105-118`, `File.php:98-111`,
`Library.php:367-376`, which loads only items out of the trash): no alt text, no address, nothing that tells the two
apart. A restricted item reads the same to a caller without a token ("Access"), so nothing tells it from these
either. The id stays stored, so the item's return would bring it back; a write giving it back is taken ("Writing an
image or a file"). What a field holding an item of the other kind (a document in an image field), which no write can
store, reads is unspecified.

### Writing an image or a file

A create, an update, a global's `PUT` and a draft's save write an image or file field under every rule of
"Create", "The data" (keys, strings stripped at both ends and blank as null, nothing half-written), as a relation to
one type is written ("Relations", "Writing a relation"; `Image.php:83-87`, `ContentStore.php:2288-2371`):

| Given | Optional field | Required field |
| --- | --- | --- |
| left out, on a create or a translation added | null | a 422 |
| left out, on an update | kept | kept |
| `null`, or a blank string | null | a 422 |
| a value | an item's id, below | an item's id, below |

- The value is an **id**: a JSON number whose value as written is whole and at least 1, as a relation's id is
  judged (`5`, `5.0` and `5e0` are 5; `0`, `-1`, `5.5` are 422s), up to `9223372036854775807`. A value of another
  JSON type is a 422 whatever it holds: a string id (`"11"`), `true`, a list, an object.
- The item must be **in the library, out of the trash, and of a kind the field takes**: an image for an image field;
  for a file field a document whose extension is one of `accept`. An id the library does not hold, a trashed item's,
  a document in an image field, an image in a file field and a document of an extension the field does not take are
  422s (`ContentStore.php:2350-2371`).
- **Visibility does not matter**, and **no capability of the library is asked**: a caller who may write the entry
  may give it any item the library holds, a restricted one too. `upload_media` and `edit_others_media` are the
  admin's (`MediaPolicy.php`).
- On an update, a `PUT`, a draft's save and a publish, an id the field **already holds** (in the locale written, for
  a localized field) is **not checked again**: written back as a read handed it out, a field keeps an item trashed
  since (`ContentStore.php:2288-2338`). Any id the field does not hold must pass every rule above, a trashed item's
  held by another field included.

**Errors** are a relation's: the create's 422 with `errors`, keyed by the field's name; an item that is not there or
not of the field's kind may be reported only once the request has no other value fault. **The answer** is the payload,
each image and file read as above.

### Where and sort

`where` takes an image or file field as a key as it takes a relation to one entry of one type ("Relations", "Where and
sort"): its value is an item's id, a JSON number whose value is whole and at least 1; the operators are `=`, `!=`, `in`
and `not_in`, with `null` as for every field ("Where", "Null"). It compares the id stored, whatever became of the item:
a trashed item's id, and one the library never held, still find what holds it. A localized one compares the locale
read's. An id written with a point or exponent (`11.0`) is unspecified. A value of another JSON type, `0`, a negative
id, `true`, a list or an object where the id goes, and the ordering operators `<`, `<=`, `>`, `>=` are 422s (PHP
differs, see "PHP behaviour not copied", 117). No image or file field is a `sort` key: a 422 (PHP sorts by the id; not
tested).

### The media route

Two routes serve the files, outside the API prefix and on every host the app serves (`routes/media.php:13-14`,
`MainstayServiceProvider.php:133-135`):

| Route | Serves |
| --- | --- |
| `GET <public>/{file}` | a copy of a **public** image, or a **public** document, neither trashed |
| `GET <signed>/{file}?expires=<seconds>&signature=<signature>` | a copy of an image, or a document, **public or restricted**, not trashed, while the signature holds |

PHP's `<public>` is `/media` and `<signed>` `/media/s`, at the root of the host; the Rust and Go apps use the same
paths. The suite learns them only from the addresses payloads give, and holds an app to this: every public address it
gives is `<origin><public>/<file>`, every signed one `<origin><signed>/<file>?...`, one `<public>` and one `<signed>`
for the app, not the same.

**`{file}`** is a copy's name or `<hash>.<extension>` of a document, nothing else
(`MediaFileController.php:38`): `[0-9a-f]{64}`, then `-<w>` or `-<w>x<h>-<fx>-<fy>` for a copy, then `.` and the
extension. Any other name (another case, a path segment, `..`, `%2e%2e`, an encoded `/` or `\`, NUL, a double
extension) reaches no file: 404, its body unspecified. A trailing `/` is unspecified (PHP: the same file).

**What is served** (`MediaFileController.php:52-115`): the name's hash names an item of the library; for an image, the
name is one of its copies, of a size some image field declares, in a format written (a copy of a size no field declares
may be answered 404, see below); for a document, the name is its hash and its kind's extension. **An original is never a copy's name**, so no name reaches it, `<hash>.png` and
`<hash>.jpg` included, at either route, whatever the caller holds.

**Who is served.** The public route serves a public item out of the trash, to anyone. The signed route serves any
item out of the trash, to anyone holding a valid signature. Neither reads an `Authorization` header or a cookie: a
bearer token reaches nothing more there (PHP's admin session does, admin-only). So a restricted file is reached only by
a signed address, which only a read with a token of an entry or global holding it hands out ("Reading an image",
"Reading a file", "Access"). The signed route itself asks for no token: whoever holds the address is served.

**Signed addresses** (`Media.php:266-275`, Laravel's `URL::temporarySignedRoute()` and `signed` middleware):

- `expires` is the moment the address stops working, Unix seconds, 60 minutes after the read that gave it
  (`mainstay.media.url_minutes`, 60). It works up to and including that second.
- `signature` binds the file's name and `expires`, by a secret only the app holds; how it is made is each app's own
  (PHP: HMAC-SHA256 of the whole URL with the app key, so it binds the host too). It must not be forgeable: an app
  signs with a key of at least 256 random bits.
- **Without a usable key an app serves nothing**: the Rust and Go apps, whose key is `APP_KEY` (and every one of
  `APP_PREVIOUS_KEYS`), 32 random bytes, answer every request but the health check 500 where it is missing or shorter, before anything
  is read or written, and log why; their commands run, `key:generate` among them. A key that is set and malformed
  may stop the app before it listens. (PHP has no check of its own: a Laravel app without `APP_KEY` fails where
  it needs the encrypter, its web pages among them, with `MissingAppKeyException`.)
- A request to the signed route whose `signature` or `expires` is missing, changed, or past, or that names another file
  than the one signed: **403**, its body unspecified, before the file is looked at, so it tells nothing of what is
  there. A valid signature for an item trashed since, or that names nothing served: the 404 below.
- The query of a signed address at the public route is ignored: a restricted file there is the 404.

**Refused: 404**, the same answer whatever the reason, so which items exist, which are restricted and which trashed is
not told: a well-formed name whose hash no item has; a restricted item's file at the public route; a trashed item's at
either route; an original; a copy in a format or at a size not written; a document under another extension. A copy at
a size **no image field declares** may be answered this 404 whether or not it was ever written (the Rust and Go apps
do; PHP serves one it wrote, 121): only the copies a payload names must be served. It carries
`Cache-Control: no-store` and `X-Content-Type-Options: nosniff` (`MediaFileController.php:169-172`); its body is not
looked at, but every such 404 of one app is the same, status, `Content-Type` and body.

**The answer** (`MediaFileController.php:63-89`):

- `200`, the file: a copy's bytes, or a document's bytes exactly as uploaded.
- `Content-Type`: `image/avif` or `image/webp` by the copy's extension; a document's stored type, which may carry
  parameters (PHP adds `; charset=utf-8` to `text/plain` and `text/csv`).
- `X-Content-Type-Options: nosniff` and `Content-Security-Policy: default-src 'none'; sandbox`, always.
- `Content-Disposition`: exactly `inline` for a copy, with no filename or other parameter: the image's upload name,
  which no payload shows, is not given away (`MediaFileController.php:76-78`); `attachment` for a document, with
  its `name`, in `filename*=UTF-8''` encoding where it is not plain ASCII and an ASCII `filename` beside it.
- A **public** item out of the trash: `Cache-Control: public, max-age=31536000, immutable` (a year: a name never
  changes what it serves) and an `ETag`; a request whose `If-None-Match` holds that tag, or is `*`, is answered **304** with no
  body. Anything else (a restricted item by its signed address): `Cache-Control: private, no-store` and no `ETag`, and
  no conditional header makes it a 304.
  Order of the directives is not part of the contract; `Last-Modified` is unspecified (PHP: the file's).
- `If-Modified-Since`, `If-Match` and `If-Unmodified-Since` on a public file are unspecified, and so is a signed
  address whose query has parameters added, repeated or re-encoded.
- `HEAD` and `Range` are unspecified (PHP: the headers alone, and `206` for a range). So is a signed address of a
  public item, which no payload hands out (PHP serves it, cached as public).

A public copy served is cached by whoever got it for a year: making the item restricted or trashing it later (both
admin-only) stops the route serving it, not the copies cached.

### Access

Who reads an image or file field is who reads the entry or global ("Access"): an internal one is absent for a reader
who may not see the type's internal fields, and nothing of what it holds is read.

A **restricted** item is read whole, with its signed addresses, only by a caller holding a **stored token**, any token
that may read the entry or global. To a caller **without a token** (nobody, reading a public type) an image or file field
holding a restricted item reads as the item's **id alone**, a JSON integer, exactly as missing media does: at every
`depth`, in an entry, a listing, an entry embedded by a relation, a page found by `GET /path` and a global
(`Api/Payload.php`). So nobody is never handed a signed address, and cannot tell a restricted item from a trashed or
unknown one. A public item reads whole to nobody too. No read answers 403, and no write asks any capability but the
entry's.

PHP renders its own public pages (Blade, out of scope) from the item itself, not from this payload: `Media::picture()`
and `url()` there still print a restricted image or document with a signed address for any visitor, as before.

### No limits

None beyond PHP's own, all of which are the upload's (admin-only): a document of at most `max_document_kb`, 20 MiB,
and an image PHP has the memory to decode (`Library.php:192-196`, `504-524`). A field holds one item; several are
several blocks, each holding one ("Blocks").

### Seeding media

`fixtures/seed.json` holds `media`, a list of the items every app holds before the suite runs, each with:

- `id`, the item's, stored as given;
- `file`, its file under `contract/fixtures/` (`media/split.png`), and `name`, what it was uploaded as;
- `visibility`, `public` or `restricted`, and `trashed`, `true` or `false`;
- for an image, `focal` (`[50, 50]` where left out) and `alt`, a string for every content locale;
- for a document, `title` and `description` where it has any, strings by locale.

A seed command loads them **before the entries**, which name them by id, and for each:

1. reads the file and takes its SHA-256 as its hash and its length as its `bytes`;
2. decides its kind: an image if its bytes are a JPEG, PNG, GIF or WebP, else a document of its extension's kind in the
   table, whose bytes are that kind's (PHP sniffs them); anything else fails the seed;
3. for an image: decodes it, turns it upright by its EXIF orientation, records its width and height, and writes every
   copy "Sizes and copies" names, or makes sure each is written when first asked;
4. keeps the file as uploaded where no route reaches it (an image's original), or where the route serves it (a
   document);
5. stores the item with its id, kind, hash, type, name, bytes, dimensions, focal point, alt text, title, description and
   visibility, trashed where `trashed` is `true`.

An entry's image and file fields in the seed hold ids, stored as given, after the media: they may name a trashed item
or one the library does not hold, which a write would refuse (PHP: `php/prepare.php` uploads with `Library::upload()`,
gives the row the fixture's id, trashes it with `Library::delete()`, and writes the entries' ids into the rows it puts
back, localized ones into their translations). The files are small and committed; nothing else is copied into the app.
The same bytes uploaded twice are one item, so no two seeded items share a file.

### The fixture media

`fixtures/seed.json` declares, after the earlier types:

- `album` (public), which the suite reads: `cover` (image: `square` `[120, 120]`, `wide` `[300]`, `huge`
  `[1200, 400]`, larger than any original), `backdrop` (image, localized, `thumb` `[160, 90]`), `leaflet` (file, every
  extension) and `proof` (image, internal, `thumb`).
- `gallery` (public), which the suite writes as it does `sample`: `photo` (image, required, `thumb`), `snap` (image,
  localized, `thumb`), `paper` (file, `pdf` only), `attachment` (file) and `album` (relation to one `album`, which
  embeds an album's images and files). No entries in the seed.
- `emblem` (public global): `logo` (image, `thumb`) and `sheet` (file). Not written in the seed; the suite writes it,
  so **its first tests need it unwritten**.
- The token `admin_galleries` (`edit_galleries`, `edit_published_galleries`, `publish_galleries`, no media capability).

And the items:

| id | file | kind | visibility | trashed | what the suite uses it for |
| --- | --- | --- | --- | --- | --- |
| 11 | `split.png`, 320 by 160 | image, focal `[0, 50]` | public | no | flat grey left, noise right: a crop around the left edge is flat |
| 12 | `split-flipped.png`, 320 by 160 | image, focal `[0, 50]`, alt `""` | public | no | the mirror image: the same crop is noise; decorative alt text |
| 13 | `portrait.jpg`, stored 300 by 200 | image, focal `[50, 30]` | public | no | EXIF orientation 6 (upright 200 by 300), a description and a GPS position no copy may hold |
| 14 | `restricted.png`, 200 by 100 | image | restricted | no | signed addresses; smaller than `wide` |
| 15 | `trashed.png` | image | public | yes | missing media; never served |
| 21 | `brochure.pdf`, named `Brochüre 2026.pdf` | document | public | no | a non-ASCII name; a title in `en` only |
| 22 | `minutes.txt` | document | restricted | no | a signed download; refused by `paper` |
| 23 | `prices.csv` | document | public | yes | missing media; never served |

Albums: 1 (`en`, `nl`) holds 11, 21, `proof` 12 and `backdrop` 13 in `en` and 12 in `nl`; 2 (`en`, `nl`) holds 14 and
22, `backdrop` 14 in `nl`; 3 (`en`) holds only trashed items, 15 and 23; 4 (`en`) holds ids the library never had,
999, 998 and 997; 5 (`nl`) holds 13 and 21; 6 (`en`, `nl`) holds 12 alone.

## Blocks

A **site block** is a part of a page the site declares, a hero, a grid of tiles, a figure, with **fields of its own**,
declared as an entry's are. A type that **names blocks** holds them in its implicit `content`, among the text, and a
block that names blocks holds them inside it, its **inner blocks** (`Content/Block.php`, `Fields/Blocks.php`,
`Fields/Content.php`). Blocks are data: an app takes a content, checks every block in it against its declaration and
every field against the field's rules, stores it and answers it, each block's data read as the same fields of an entry
are, relations to a depth and images with their copies. No app renders a block over the API; drawing one (PHP's view
`blocks.<handle>`, `@field`, `@inner`), the admin's page builder and its editor are not part of this contract.

### Declaring blocks

A block is declared by

- `handle`: what a stored block's `type` says, lower snake_case `[a-z][a-z0-9_]*`, unique among the blocks (PHP: the
  class name with `Str::snake`, `Block.php:63-66`; two blocks of one handle are refused, `Mainstay.php:770-781`). A block
  handle may equal a type's: the two are never in one list.
- `fields`: a list as a type's ("Declaring a type"), of any field type but `terms` (`Mainstay.php:958-967`: only an
  entry holds terms), with `required`, `max`, `min`, `default`, `options`, `to`, `many`, `sizes` and `accept` as there.
  A field is never `localized` (a block is translated with the content holding it) nor `internal` (a block is read whole),
  and none is named `id` (`Blocks.php:78-96`). Names follow "Declaring a type" except that the entry's reserved names
  are not reserved here: a block may hold a `title` or a `type`. A block may hold no field at all.
- `blocks` (optional): the blocks it holds inside it, by handle, itself among them if it likes; and `text` (optional,
  `false` where not declared): whether it also holds text among them (PHP's `#[Blocks([...], text: true)]` on the block
  class, `Blocks.php:52-74`). A block declaring neither holds nothing inside it. A block declaring `text` with no
  `blocks` holds text alone.

An **entry type** names blocks with `blocks`, the handles its content takes at its top level, each once (PHP's
`#[Blocks([...])]` on the type, `Mainstay.php:882-930`). Its content holds text at its top level whatever it names. A
global and a taxonomy name none in this contract: their `content` (a taxonomy's) holds text alone. PHP names blocks only
for a type with a page, a `#[Route]` or the admin's `HoldsPage` (`Mainstay.php:917-921`); that is the admin's matter
(somewhere to edit a block on), not seen over the API, and the other apps may let any entry type name blocks. (PHP also
lets a routed taxonomy and a global edited as a page, the parts plugin's, name blocks: not in this contract.)

A type's description says nothing of its blocks: `input.properties.content` is the document root of "Rich text", as for
a type that names none (`RichText.php:76-85`); `/schema` need not describe a block either, and PHP's describes none
(`Api/Schema.php:118-120`, "Schema", "Each field type").

### The block node

In the content of a type that names blocks, a block is a node of the document:

```json
{"type":"block","attrs":{"id":"hero-1","type":"hero","data":{"headline":"Front","intro":null,"tone":"dark","wide":true}},
 "content":[...]}
```

- `type`: `block`, exactly.
- `attrs`: an object with exactly `id`, `type` and `data`:
  - `id`: the block's id, a string of 1 to 255 characters, unique among all the blocks of the document ("Ids" below);
  - `type`: the block's handle;
  - `data`: an object, the block's fields by name.
- `content` (optional): what the block holds inside it, a list of nodes: blocks it names, and, where it holds text, the
  block nodes of "Rich text", "The document" (`paragraph`, `heading`, `blockquote`, `code_block`, `bullet_list`,
  `ordered_list`, `horizontal_rule`). A block holding nothing inside it has no `content`.
- `marks` (optional): `[]` alone, as every node that is no inline node takes no mark. Given, it is stored and
  answered back.

No other member, and no `text`. **Where a block may be**: in the root's `content`, of a type its type names; and in the
`content` of another block, of a type that block names. Nowhere else: never inside a paragraph, heading, quote, list or
list item, never in a rich text field, a block's included, and never in the content of a type that names no blocks
("Rich text", "Blocks in a document"; `Document.php:247-260`). Text stays where "Rich text" puts it: inline nodes only in
a paragraph, heading or code block, so a block holding text holds it in paragraphs and the like, never a bare `text`.

The rest of the document is "Rich text"'s in every rule: the closed schema, the root holding at least one node (a
block counts), text and hrefs taken and answered as written.

### Writing blocks

A create, an update, a translation added and a draft's save write the content of a type that names blocks under every
rule of "Rich text", "Writing a document" (left out, null, blank, a document) and these:

**What may be where.** A block whose `type` is not one its place names is a 422: a handle no block has (`retired`), one
named only elsewhere (a `tile` at the top level where the type names `tile` only inside a grid), one spelled in another
case (`Hero`). So is a block inside one that holds none, text inside one that holds no text, a block where a block may
not be, `attrs` missing, null or not an object, a member of `attrs` beside the three, a `type` that is not a string,
`data` that is a string, a number, a boolean or a list holding something, `content` that is not a list (`null`
included) and `marks` that are not `[]`. `"data": null`, `"data": []` and a blank string are no data, read as `{}`
(`Fields/Content.php:81-112`, `Blocks.php:102-127`).

**Strings.** A block's `attrs` are values, not text: every string in them, its `id`, its `type` and every string in its
`data`, is stripped at both ends and blank is null as "Create", "The data" says (`" hero "` is `hero`, `" kept "` is
`kept`). Everything else in the content is a document's and is kept as written: the text around the blocks, the text
inside them, and a rich text field in a block's data, which is a document of its own ("Rich text", "Writing a
document"). PHP: `ApiController.php:207-276` takes the content as sent and only the blocks' attrs as stripped.

**Data.** `data` holds the block's fields by the names declared; any other key is a 422 (unlike an entry's unknown key,
a value fault naming `content`, below). Left out, null, `[]` or blank, `data` is `{}`. Each field is written as the same field of an entry
on a **create** ("Create", "The data", "Each field"): left out, its `default`, `false` for a required boolean, null
where optional (`[]` for a list relation), a 422 where required; `null` or blank, null, `false` for a required boolean,
a 422 for any other required field; a value of the field's JSON type within its constraints, or a 422; relations,
images, files and documents as "Relations", "Media" and "Rich text" say. A block is written whole every time: a field
it leaves out takes its default again, whatever the block held before (there is no update of one block; the content is
one value, given whole or left out).

**Ids.** An `id` left out, null or blank (once stripped) is given one by the app: a string of 1 to 255 characters no
other block of the document holds, which the block keeps (PHP: a ULID, `Blocks.php:255-268`). Every later read answers
the id stored, until a write gives the block another. A given id is kept as written once stripped: any string of up to
255 characters, `é <b>` included. An id that is not a string (a number) or longer is a 422, and so is one id given to
two blocks **anywhere** in the document: side by side, a block and one inside it, blocks inside two different grids,
at any depths (`Content.php:68-145`). Ids are compared once stripped, character for character: ` a ` and `a` are one
id, `a` and `A` two, `1` and `01` two. Only the ids of blocks count: a block's data is not looked into, so a string
in it, or text in a rich text field of it (which holds no blocks), that reads like an id is no second holder of it.
Blank ids are none, and each such block is given its own. Like every fault of the content it is a 422 keyed by
`content`, a place allowed (PHP keys the later block's id, `content.content.1.content.0.attrs.id`), and nothing is
written. A draft's save is refused the same way. Each locale's content is its own document ("Locales" below).
An id says which block is which across writes: moving a block keeps its id, and an app keeps no other identity.

**What a block holds inside it** is written as the content is: its blocks by its own list, each checked the same way,
to any depth. A block written with `"content": []` holds nothing and is answered without `content`.

**Errors.** A fault anywhere in the content, in a node, a block's attrs or a field of its data, is a value fault of
`content`: the create's 422 with `errors` ("Create", "Errors"), keyed by `content` or by `content` followed by `.` and a
place (`content.content.3.attrs.data.headline`, `content.content.0.content.1.attrs.type`); which place is not part of
the contract, and the suite compares the part before the first `.`. A target or an item that is not there may be
reported only once the request has no other value fault, as "Relations" says.

**The answer**, and every read after it, holds the content as "Reading blocks" says: the text as written, each block
with its id (given or written), its type, its data with every declared field, read at depth 1, and its inner blocks.

### Reading blocks

The content of a type that names blocks reads in every payload, a listing, an embedded entry, `GET /path` and a draft
included, as stored, except each block's `data` (`Content.php:195-281`, `Payload.php:64-83`):

- `data` holds **every field the block declares**, in any order, each read as the same field of an entry is, and
  nothing else: `{}` for a block with no field.
- A **relation** field in a block reads at the read's depth exactly as one on the entry holding the content: at depth 0
  its references; at depth `d` ≥ 1 each target the reader may embed as its payload at depth `d - 1`, each other one as
  its reference ("Relations", "Reading: depth"). A block is no level of depth: a tile's person in a grid in a column reads
  as the entry's own relation would.
- An **image** or **file** field reads as on an entry ("Media"): the item whole with the copies the field's sizes name,
  its id where it is missing.
- A **rich text** field reads as its document, or null.

**Access.** Who reads the content reads every block in it: there is no internal block or block field. A block's
relation to a type the reader may not read stays a reference (a private type to nobody), and a **restricted** image or
document reads as its **id** to a caller without a token, at every depth, wherever the block is
(`Payload.php:20-25`, `85-88`). An embedded target holds the internal fields of its own type only where the reader
sees them.

**Locales.** `content` is localized: each locale holds its own document and its own blocks, which may share ids or not.
A translation added without `content` holds null. A target not written in the locale read reads as its reference, as
anywhere. An image's alt text and a document's title are the locale read's.

**What a write never stores**, a seed or a database edited by hand may hold; a read then answers what a write would
have made of it, never a 500 for any of these (`Content.php:218-254`, `Blocks.php:136-160`, `210-253`):

- a block whose type its place does not name (a handle no block has any more, or one named elsewhere) is not there,
  with everything inside it;
- text inside a block that holds no text, and blocks inside one that holds none, are not there;
- a key of `data` its block does not declare is not there;
- a value past a `max`, a `min` or `options` its field declares now is answered as stored, as an entry's is (writing
  it back is the 422 any write of it is);
- a field the stored block lacks reads its `default`, else as left out on a create (null, `[]`, `false` for a required
  boolean); a required field of another type that lacks one reads unspecified (PHP: its type's empty value, `""` or 0);
- a block left holding nothing has no `content`.

- a block whose `type` is no string, or a handle with spaces around it (`" callout "`), names no block: it is not there;
- an `id` that is no string reads as a new id, as a blank one does;
- `data` that is no object (`5`, `"x"`, `[1]`) reads as a block stored with no data: each field its default, else as
  left out on a create;
- a rich text field in `data` holding no document (`42`, `{}`) reads as null ("Rich text", "Reading").

So writing back a read drops what a read left out. Unspecified: a stored block whose `id` is missing or blank (PHP gives
it a new id on every read), one whose field other than rich text holds a value it cannot read (PHP: a 500), and a
content whose read leaves no node.

**One id stored twice.** No write stores it, but a content written before this was refused may hold it (PHP took one
id at different places until slice 14). A read answers it 200, never a 500, and its blocks **distinct ids**: one
holder of a stored id (PHP: the first in document order) the stored id, every other a new one, which is another on each
read (`Content.php:271-273`). A later write of that locale that leaves `content` out (an update, a draft's save, the
publish of a draft that does not hold `content`) checks the content **stored live** in that locale and is a 422 keyed by
`content`, writing nothing. A draft's save is checked so even where the draft already holds a `content` of its own,
which is not what is checked. One that gives `content` (and the publish of a draft that holds it) is checked as given
instead, so writing back a read stores the ids that read answered, and later reads answer them. A locale with nothing
stored live has nothing to check.

### What a content already holds

On an update, a translation's write, a draft's save and a publish, a relation target or an image or file the content
**already holds** is not checked again: **anywhere** in the content of the locale written, in any block at any depth,
it may be given back, moved to another block or named by another block too, and a target or item trashed since is
taken (`ContentStore.php:2298-2335`, which compares type and id over the whole field). One the content does not hold
must be there, as anywhere else; a trashed target held by another field or another entry is no help.

### Where and sort

Nothing of a block is a `where` key or a `sort` key: `content` is none ("Rich text", "Where and sort"), and a block's
field is no field of the type (`{"headline":"Front"}`, `{"content.hero":1}` are keys the type does not have). A 422,
to nobody as to a token.

### Drafts of blocks

A draft holds the content as any field ("Drafts"): saved whole, compared whole with what is live (a content equal to
it is no change: a save holding only that answers 204), and read with each block's data as "Reading blocks" says, at
depth 1. A save checks every rule above but `required`: a block's required field may be left out, null or blank in a
draft, and reads unspecified there (PHP: the field's empty value). Publish refuses it with a 422 keyed by `content`
(a place may follow), and writes nothing. A block saved without an id is given one at the save; the draft and the
publish keep it.

### No limits

None beyond PHP's own (the owner's decision): no count of blocks, a body of up to 1 MiB, and no depth of blocks inside
blocks beyond the document's ("Rich text", "Writing a document", "How deep"). What every app takes: 100 levels as
MySQL's `JSON_DEPTH` counts them, which is 48 columns inside each other (PHP on MySQL stops there). PHP on PostgreSQL and
SQLite, and the Rust and Go apps on every database, take 252 blocks inside each other, which is about as deep as a body
of 512 arrays and objects holds; the apps take more. Deeper is taken or refused with a 422, and is never a 500, on any route: a write,
a read at any depth, a draft, its publish, an embedding.

### The fixture blocks

`fixtures/seed.json` declares `blocks`, a list beside `types`, each with `handle`, `fields` and optionally `blocks` and
`text`, and two types that name them:

| block | fields | holds inside it |
| --- | --- | --- |
| `hero` | `headline` (text, required, `max` 40), `intro` (textarea), `tone` (select `light`, `dark`, required, default `light`), `wide` (boolean, required, default `false`) | nothing |
| `tile` | `title` (text, required), `span` (integer, required, 1 to 4, default 1), `weight` (number, 0 to 10), `day` (date), `at` (moment), `person` (relation to one `person`), `refs` (relation to a list of `person` and `dossier`), `sample` (relation to one `sample`) | nothing |
| `figure` | `photo` (image, required, `strip` `[200, 50]`, a size no other field declares), `caption` (text), `attachment` (file, `pdf`) | nothing |
| `callout` | `body` (rich text) | nothing |
| `grid` | `columns` (integer, required, 1 to 6, default 3) | `tile` |
| `column` | none | `tile`, `figure`, `callout`, `column`, and text |

- `landing` (public, route `/landing/{slug}`, `slug` text required and localized), naming `hero`, `grid`, `column`,
  `figure` and `callout`. No entries in the seed; the suite writes it as it does `sample`.
- `showcase` (public, no route; PHP: `HoldsPage`), naming the same five. Its two entries hold content stored as given,
  which a seed command stores without checking it:
  - 1 (`en`, `nl`): in `en` a paragraph; `hero-1`; `grid-1` holding `tile-1` (person 1; refs person 2 and dossier 1,
    private) and `tile-2` (person 3; refs dossier 2, both `en` only); `figure-1` (image 11, file 21), `figure-2`
    (image 14, restricted), `figure-3` (image 15 and file 23, trashed); `column-1` holding a heading and `column-2`
    holding `callout-1`. In `nl` `hero-1` and `grid-1` holding `tile-1` (person 3, refs dossier 2 and dossier 1).
  - 2 (`en`): what no write stores, as "Reading blocks" lists it: a block of the handle `retired`, a `tile` at the top
    level, a hero lacking three fields (`hero-2`) and one with a key it does not declare (`hero-3`), a grid holding
    text, a tile and a `retired` block (`grid-2`), a hero holding a tile (`hero-4`), a grid with `"content": []`
    (`grid-3`), and a paragraph.

The suite updates no seeded showcase: it gives showcase 1's content back in a draft equal to what is live (204), and
saves a draft of it that it discards.

## Schema

`GET /schema` (slice 15) answers the JSON Schema 2020-12 of **every payload the caller may be handed**: one
definition per type it may read, describing that type's entry or global payload exactly as every read, listing,
`GET /path`, write answer (create, update, global `PUT`) and draft publish answers it to that caller, embedded
payloads and media included (`routes/api.php:20`, `ApiController.php:35-38`, `Operations.php:65-68`,
`Api/Schema.php`). It is a read: no capability is asked, nothing is written. What a write **takes** is not in it:
that is each type's description, `input` ("The type description"), and the rules of "Create", "Update" and
"Globals" ("Payloads and writes" below).

### The document

```json
{"$schema":"https://json-schema.org/draft/2020-12/schema","$defs":{
  "article":{"type":"object","properties":{"id":{"type":"integer"},"type":{"const":"article"},...},"required":[...],"additionalProperties":false},
  ...,
  "Media":{...},"File":{...},"Node":{...}}}
```

Fixed:

- The answer is a JSON object holding `$schema`, exactly `https://json-schema.org/draft/2020-12/schema`, and `$defs`,
  an object. It may hold `$id`, `title`, `description` and `$comment` beside them, and nothing else.
- Each type the caller may read has **one definition, at its handle** (`$defs.article`, `Schema.php:54`): exactly the
  types `GET /types` lists the same caller ("Access", "Nobody and what is not public"), none more. Every other
  definition (an image, a file, a node of a document; PHP's `Media`, `File`, `Node`, `Schema.php:63`) has a name
  beginning with an upper case ASCII letter, which no handle does; those names, and which such definitions there
  are, are the app's own.
- Every `$ref` is local, `#/$defs/<name>` (the name a JSON Pointer token, `~0`/`~1` escaped, percent-encoded where a URI
  needs it), and names a definition the document holds. No remote reference, no `$id`-relative one, no `$anchor`.
- **The vocabulary** is closed, so any consumer and the suite can evaluate every keyword: `$schema` (the root only),
  `$id`, `$defs`, `$ref`, `$comment`, `title`, `description`, `type`, `const`, `enum`, `properties`, `required`,
  `additionalProperties`, `items` (one schema), `anyOf`, `oneOf`, `allOf`, `maxLength`, `minimum`, `maximum` and
  `format`, the last only as `date` or `date-time`. `type` names only the seven JSON Schema types. Nothing else:
  no `default`, `examples`, `readOnly`, `pattern`, `minLength`, `uniqueItems`, `if`, `not`, `$dynamicRef` or
  `unevaluatedProperties`. Every keyword that bears on a value is read as an assertion, `format` included, as the suite evaluates it (`suite/jsonschema.ts`); a consumer whose validator reads
  `format` as an annotation loses nothing, since every payload meets it.

### A type's definition

Written out, not behind a `$ref`, `allOf` or `anyOf` (`Schema.php:54-60`):

- `"type": "object"`, `"additionalProperties": false`, and `properties` holding **exactly the keys of the payload**
  for that caller: `id`, `type`, `locale`, `uri` (an entry type's, a taxonomy's included; never a global's),
  `createdAt`, `updatedAt` ("The entry payload", "The global payload"), then `title` and `content` (an entry type's,
  "Rich text", "The implicit content") and every declared field the caller may see, internal ones only where it sees
  that type's internals ("Access"). These are exactly `input.properties` of `GET /types/{type}` for the same caller,
  with the six keys a read adds.
- `required` lists **every** key of `properties`, in any order: a payload never leaves a key out, null being how it
  says nothing is there (`Schema.php:58`).
- `properties.type` is exactly `{"const": "<handle>"}`.

So a payload with a key added (an internal field to a caller who may not see it among them) or one left out is
refused by the definition.

What the six keys take, fixed: `id` an integer and nothing else; `type` the handle alone; `locale` a string; `uri` a
string or null; `createdAt`, `updatedAt` a moment (`date-time`). Free: whether `locale` narrows to the content locales,
`uri` to a string beginning `/`, and the stamps to never null (PHP admits null in both, `Schema.php:49-50`, which no
payload holds).

### Each field type

A field's property takes exactly what a payload of that field holds, which is what "Field types" and each section say a
read answers. Fixed, and tested value by value on every declared field of the fixture:

| `type` | the property takes | and refuses at least |
| --- | --- | --- |
| `text` | a string of at most `max` characters (255 where not declared; characters as JSON Schema counts them, code points) | a longer string, a number, a boolean |
| `textarea` | any string | a number, a boolean |
| `integer` | a whole number within `min` and `max` where declared, inclusive | one past either bound, `1.5`, `"1"`, `true` |
| `number` | a number within `min` and `max` where declared, inclusive | one past either bound, `"1"`, `true` |
| `boolean` | `true`, `false` | `0`, `"true"` |
| `date` | a string, `format: date` (`YYYY-MM-DD`) | `05-03-2026`, `today`, a number |
| `moment` | a string, `format: date-time` | a date alone, `now`, a number |
| `select` | each of `options` | any other string, a number |
| `relation`, to one | the reference ("Relations", "Declaring a relation"), **null whether or not required**, and the payload of each target type the caller may read, as that type's definition takes it | a list; to one type a string or an object; to several a bare id, a member missing or added, and a `type` not in `to` where the caller may read every type in it |
| `relation`, a list | a list of what one takes, null not among them; `[]` | null, a bare reference, `[null]` |
| `terms` | a list of term ids, and of the taxonomy's payloads where the caller may read it; `[]` | null, `[null]`, `["1"]`, a bare id |
| `richText` (`content` too) | a document (an object, `type` `"doc"`, `content` a list of nodes) **and null, whether or not required** | `{"type":"paragraph",...}`, `{"type":"doc"}` with no `content`, a node with no `type`, a string, a list |
| `image` | the image as "Media", "Reading an image" says, the id alone (missing, or restricted to a caller without a token), and null, whether or not required | a string id, `{}`, a list, a file's payload, an image's with a key added or left out |
| `file` | the document as "Media", "Reading a file" says, the id alone, and null, whether or not required | a string id, `{}`, a list, an image's payload, a document's with a key added or left out |

Every scalar field (`text` to `select`) **takes and refuses exactly what its `input` fragment does** ("The type
description"): the same type, nullability (null where optional, never where required), bound and options. A localized
field is described once: a payload holds its value in the locale read, under the same fragment.

Rich text reads null where it is required for the one reason "Rich text", "Reading" gives: a stored value that is no
document (essay 1's `lede`). So its property takes null where its `input`, which a write is held to, does not. A relation
to one, an image and a file take null whether or not required in `input` too ("Relations", "Declaring a relation";
"Media", "Declaring an image or a file field").

An embedded entry is described by its own type's definition **for the same caller**, internal fields and all, at every
depth: so a token that sees samples' internals but not links' is described a link without its internals embedding a
sample with them, as it reads them ("Relations", "Reading: depth"). A target type the caller may not read has no
definition, and a field pointing at it takes the reference alone (nobody reading a story's `file`, a `dossier`, is told an
integer or null).

A reference to several types where the caller may not read one of them takes **any string** as its `type`, beside
its `id`, and names no handle of a type the caller may not read (nobody reading `link.either`, to `sample` and the
private `scrap`, is told a reference whose `type` is a string, and `sample`'s definition). A read still hands that caller
the reference to a private target (`{"type":"scrap","id":3}`), which the schema must take; in the closed vocabulary
only `const` or `enum` take one string and refuse the rest, and both name it, while `not` and `pattern` are not in
it. So any string is the smallest honest description: the schema takes a reference naming a type `to` does not name,
which no read hands out and every write refuses (a 422, "Relations", "Writing a relation"). How it is written is free
(`{"type":"string"}`, or an `anyOf` beside an `enum` of the readable targets) as long as it takes every string and names
no private handle. To a caller who may read every type in `to` the `type` takes each handle in it and nothing else.

Free: how nodes of a document are described beyond the above (PHP lists the node types, `Schema.php:121-135`, and
describes neither marks nor attributes); whether a block's data in a content is described (PHP describes none:
`attrs` is any object); whether an image's `sizes` are narrowed to the field's declared sizes (PHP: any name); how
null is said (`"type": [..., "null"]`, `anyOf` with `{"type":"null"}`); `anyOf` or `oneOf` between a reference and the
payloads it may be (they never overlap); and whether a definition is written out at each use or reached by `$ref`.
Narrower is allowed only where every payload the app hands out is still taken.

### Who is told what

| Caller | definitions | internal fields |
| --- | --- | --- |
| nobody | the public types | none |
| any token | every type | of each type whose internals the token sees ("What each caller reads"; a global's through `edit_<handle>` or `edit_globals`, a taxonomy's through `manage`) |

- Nobody is never refused: `GET /schema` answers it the public types (`Schema.php:66-70`, the same `viewAny` as
  `GET /types`). A token that is not stored is the 401 ("Access", "The 401"), before anything else.
- Nothing about a type the caller may not read is in the document, nor in `GET /types` or any `GET /types/{type}` it
  answers that caller: no definition, no field of it, and its handle nowhere in the text, as a key, a `const`, an
  `enum` member, a `$ref` or any other string. A reference to several types names its targets only to a caller who
  may read every one of them; to any other its `type` is any string ("Each field type"; "Relations", "Declaring a
  relation").
- Nothing about an internal field the caller may not see is in the document: no property, no `required` name, in its
  type's definition or anywhere else.
- No capability but reading and seeing internals changes the document: a token that may write nothing is told what one
  that may write everything is, as long as both see the same internals.
- The document is computed for each request from the declared types and the caller's account as it is then (role,
  grants, denials and the token's capabilities, "What each caller reads"). A change applies to the next request.
- A restricted image or file is described as any other: an object or its id, since a caller without a token reads it as
  its id ("Media", "Access"). A signed address is a string like any other.
- Drafts are not described: a draft's own payload (`GET /drafts/...`, `POST /drafts`) is not in the document. What a
  publish answers is an ordinary payload, and is.

### Payloads and writes

`/types` and `/schema` are two views of one declaration. For each type and caller: the field keys of the definition
are `input.properties`; every scalar field's fragment takes what its `input` fragment takes; and a relation, terms,
image or file property takes everything its `input` fragment takes (a reference, an id, null as said above) and,
beside it, the payloads a read embeds. Neither is the write rules: a write takes what `input` refuses (a string
stripped at both ends, a blank string as null where optional, `5.0` as an id or a whole number, "Create", "The data")
and refuses what `input` takes (a target or media item that is not there, a path taken, a required field null, a
document the closed schema of "Rich text", "The document", refuses). No app is to read either schema as the write rules:
a write answers its own 422s. What every write answers, its 200 or 201 payload, is taken by `/schema` for the writer.

### Status codes, headers and caching

| Status | When |
| --- | --- |
| 200 | every caller with no token or a stored one; `Content-Type: application/json` |
| 401 | `Authorization: Bearer <secret>` naming no stored token; `{"message"}` and `WWW-Authenticate: Bearer` ("The 401") |
| 405 | `POST`, `PUT`, `PATCH`, `DELETE`; the message is not looked at |

- No 403, no 404 and no 422: the route takes no parameter and ignores any query parameter, `locale`, `depth`, `where`
  and unknown ones alike, as `/types` ignores `locale`. Two requests of one caller with the same declarations and
  account answer the same document.
- `Cache-Control` names `private` or `no-store` (or both) on the 200, for every caller: the answer depends on the
  `Authorization` header, so no shared cache may hand one caller's document to another (PHP: `no-cache, private`,
  Laravel's default). An app may add `ETag` and answer a matching `If-None-Match` with 304 for the same caller; no
  app need, and the suite sends neither.
- Never a 500: a declaration that registers is described.

### No limits

None: the document grows with the declared types and fields, and is computed per request. The suite's is a few dozen
kilobytes.

### The fixture schema

No new type, token or entry: the suite reads `/schema` as nobody and as tokens that see no internals (`viewer`), all of
them (`admin`), some (`admin_links`, `admin_samples`, `admin_entries`), a taxonomy's through `manage` (`admin_labels`,
`admin_terms`), globals' (`admin_globals`, `banner_writer`), and with denials or a stale grant (`restricted`,
`restricted_entries`, `stale`); it validates every seeded entry each reads at every depth it may ask for, every
global it reads that is written, and the payloads of entries it writes to `sample`, `scrap`, `link`, `card`, `label`,
`page`, `gallery`, `landing` and `essay`, and a sample's draft it publishes.

## MCP

`POST /mcp` (slice 16) serves the content API to an MCP client: the Model Context Protocol over its Streamable HTTP
transport, **stateless**, each POST one JSON-RPC 2.0 message answered by at most one JSON object. Its fourteen tools
are the REST routes by other names: each takes the arguments its route takes and answers what that route answers the
same caller, or refuses what the route refuses (PHP: `packages/mcp`, on `laravel/mcp` 1.1.2: `McpPlugin.php`,
`Server.php`, `Tool.php`, `Tools/`; every tool calls the `Operations` method its REST route calls,
`Api/Operations.php`). An app may build it by hand or on an MCP SDK; what follows is what goes over the wire, and
anything not named here is the app's own.

### The endpoint

- `POST /mcp` under the API prefix, beside the REST routes: the same host, prefix and middleware
  (`McpPlugin.php:49-59`, route `mainstay.api.mcp`).
- Any other method is **405**, its body and headers free: there is no SSE stream to `GET` and no session to
  `DELETE` (PHP: `Allow: POST` and an empty `text/html` body on `GET` and `DELETE`, the router's JSON 405 on the
  others).
- The request is sent with `Content-Type: application/json` and `Accept: application/json, text/event-stream`, as
  the transport asks of a client. The suite always sends both. A `Content-Type` other than `application/json`
  (parameters such as `; charset=utf-8` allowed), or none, is answered **415** by the Rust and Go apps with a JSON-RPC
  -32600 body whose `id` is null, nothing run; PHP serves it, so the suite does not send one. `Accept` is not looked
  at by the Rust and Go apps (one asking for less is served) and PHP serves it too.
- A message holding an `id` is answered `200` with `Content-Type: application/json` and one JSON-RPC response object
  (or the error status of "JSON-RPC errors" below), never `text/event-stream`. A notification (no `id`), whatever its
  method, known or not, is answered **202 with no body** and is not acted on.
- **No session.** No answer carries `Mcp-Session-Id`; no method needs an earlier `initialize` (the suite calls
  `tools/call` first thing); two requests share nothing but what is stored. A request carrying `Mcp-Session-Id` is
  unspecified, and the suite sends none.
- Nothing flows from server to client but answers: no SSE, no resumability, no requests or notifications of the
  server's own (no `sampling`, `elicitation`, `roots`, progress, logging or `list_changed`).

### Who the caller is

As on every REST route ("Access", "Who the caller is"): `Authorization: Bearer <secret>` and nothing else.

- No `Authorization` header (or one of another scheme): **nobody**, who is served: every method below answers
  nobody, and each tool reads or refuses as its REST route does for nobody (public reads; every write and draft
  call refused). A tool whose `type` names no type nobody reads, a private one or one there is not, is refused
  as its route refuses it, with the 401's refusal ("Access", "Nobody and what is not public"): the whole HTTP
  answer is the same for each such handle, status, headers and body, the request's `id` aside.
- A Bearer secret naming no stored token: **401** before the body is looked at, on every message (a notification,
  `initialize`, a body that is not JSON included), nothing run. The body is `{"message": "<text>"}` and the
  `WWW-Authenticate` header names the scheme `Bearer`; its parameters are free on this route alone (PHP: `Bearer
  realm="mcp", error="invalid_token"`, laravel/mcp's `AddWwwAuthenticateHeader`; REST's is the bare `Bearer` of "The
  401").
- No OAuth: no `.well-known` metadata, no authorization server, no other credential. A client is handed a token as
  REST's are ("Minting a token").

What a tool hands a caller is what its route hands that caller, computed from the same account, role, grants,
denials and token capabilities at the time of the call: **never more**. No entry, field, type, draft, path or media
address a route withholds is in a tool's answer, its refusal or the tool listing: no private type to nobody, no
internal field the caller does not see, no draft to a caller the draft routes refuse, a restricted image or file as
its id alone to nobody and as a signed address only to a token ("Media", "Access"), no relation followed past the
depth the caller may ask (`Operations::DEPTH`, `PUBLIC_DEPTH`). Every write asks the capabilities its route asks, in
"Create", "Update", "Delete", "Globals" and "Drafts".

### Protocol versions

Every app serves two families, a request belonging to the first unless its `params._meta` holds a version key.

**The initialize family: `2025-06-18` and `2025-11-25`.**

- `initialize` answers `protocolVersion` with the version asked for where it is one of the two, and otherwise with
  one of the two (PHP: `2025-11-25`), `2025-03-26` and `2024-11-05` aside (below). Beside it: `capabilities`, an object holding
  `tools` (an object), `serverInfo` with a non-empty `name` and `version`, the `version` `GET /` answers
  (`Mainstay::VERSION`), and optionally `instructions` (free).
- `MCP-Protocol-Version`: absent, or one of the two, is served; a version the app does not serve (`1999-01-01`) is
  **400**, nothing run, a JSON-RPC error whose code is free (PHP: -32022 with `data.supported`,
  laravel/mcp's `ValidateMcpHeaders.php:64-84`).
- `notifications/initialized` is a notification: 202. Nothing depends on it having been sent.

**2026-07-28,** a request whose `params._meta` holds `io.modelcontextprotocol/protocolVersion` and
`io.modelcontextprotocol/clientCapabilities` (an object):

- It carries `MCP-Protocol-Version` equal to that version, `Mcp-Method` equal to its `method`, and, on `tools/call`,
  `Mcp-Name` equal to `params.name`. One missing, empty or differing: **400**, `-32020`, the request's `id`, nothing
  run (`ValidateMcpHeaders.php:24-62`).
- A version in `_meta` the app does not serve: **400**, `-32022`, the request's `id`, nothing run
  (laravel/mcp's `Server.php:289-322`).
- `server/discover` answers `supportedVersions`, a list holding `"2026-07-28"`, and `capabilities` holding `tools`.
- Every other method is answered as in the initialize family. `initialize` sent this way answers as above (PHP:
  `2025-11-25`). So does `ping` (`{}`): both after the three headers above are checked, a mismatch being the
  -32020 above and a `_meta` version not served the -32022 above, as for any method.

Unspecified, and not sent by the suite: `2025-03-26` and `2024-11-05` (PHP serves `2025-03-26` in `initialize` and
the header); a request with one `_meta` version key and not the other (PHP: -32602); a 2026-07-28 header on a
request of the initialize family (PHP: 400). Which versions to serve is the owner's to change (README); the suite
asks for each served one by name.

### Methods

| Method | Answer |
| --- | --- |
| `initialize` | as "Protocol versions" |
| `ping` | a result that is an object (`{}`, members free) |
| `tools/list` | `{"tools": [...]}`, the fourteen tools in one page, no `nextCursor` ("The tool listing") |
| `tools/call` | a tool's result ("A tool's result") |
| `server/discover` | 2026-07-28, as "Protocol versions" |
| `notifications/...`, any notification | 202, no body |
| `resources/list`, `resources/templates/list`, `prompts/list` | an empty list, or -32601; `capabilities` names `resources` or `prompts` only where the list is answered (PHP: empty lists, both named) |
| `resources/read`, `prompts/get`, `completion/complete`, `subscriptions/listen`, `logging/setLevel`, `resources/subscribe` | unspecified, never content of the site (PHP: -32602 for the first two, -32601 for completion and logging, an SSE acknowledgement for `subscriptions/listen`) |
| any other method | **-32601**, the request's `id` (`nothing/known`, `tools/nothing`, `sampling/createMessage`) |

`result` objects may hold members beyond the ones named here (PHP adds `resultType`, `ttlMs`, `cacheScope` and
`_meta["io.modelcontextprotocol/serverInfo"]` to every one, laravel/mcp's 2026-07-28 members); a client ignores them.

### JSON-RPC errors

An error answer is `{"jsonrpc":"2.0","id":...,"error":{"code":<integer>,"message":"<non-empty>"}}`, `data` free, and
is never a refusal of a tool: those are results ("A tool's result").

| Request | Status | `code` | `id` |
| --- | --- | --- | --- |
| a body that is not JSON: empty, malformed, a lone surrogate escape (`"\ud800"`) | 400 | -32700 | null |
| JSON that is neither an object nor an array: `5`, `"ping"`, `null`, `true` (PHP: a 500 until this slice, `Server.php:51-65`) | 400 | -32600 | null |
| an array (a batch, removed from the protocol in 2025-06-18), whatever it holds: none of its messages is run | 400 | -32600 | null |
| an object without `"jsonrpc": "2.0"`, whose `method` is no string, or whose `id` is neither a string nor an integer (`null`, `true`, `{}`, `5.0`, `1e2`, `9223372036854775808`; `-0` is the integer 0) | 400 | -32600 | the `id` where it is a string or integer, else null |
| `params` that is not an object (`[1]`) | 200 or 4xx | -32602 | the request's |
| a method not served | 200 or 4xx | -32601 | the request's |
| `tools/call` without `name`, naming no tool there is, or with `arguments` that are not an object | 200 or 4xx | -32602 | the request's |
| 2026-07-28 headers, version | 400 | -32020, -32022 | the request's |

"200 or 4xx" is the app's choice per case (PHP: 400, 404 for -32601). Never -32603, never a 5xx, for anything a
client sends; a request is refused, or answered, never left to an internal error. `id: null` is written as `null`
(PHP leaves it out, "PHP behaviour not copied"). One fault at a time: where a request has several, which error wins is
unspecified.

### The tools

| Tool | Stands for | Arguments (`*` required) | `structuredContent` |
| --- | --- | --- | --- |
| `list-types` | `GET /types` | none | `{"types": [...]}`, the route's `data` |
| `describe-type` | `GET /types/{type}` | `type`* string, any shape | the description |
| `find-entries` | `GET /entries/{type}` | `type`* string, entry type; `where` object; `sort` array of strings; `page`, `perPage`, `depth` integer; `locale` string | `{"data","meta"}` |
| `get-entry` | `GET /entries/{type}/{id}` | `type`* entry type; `id`* integer; `locale`; `depth` | the payload |
| `get-entry-by-path` | `GET /path?uri=` | `path`* string; `locale`; `depth` | the payload |
| `get-global` | `GET /globals/{type}` | `type`* string, global; `locale`; `depth` | the payload |
| `get-draft` | `GET /drafts/{id}` with `id`, else `GET /drafts?type=&entry=` | `id`, `entry` integer; `type`, `locale` string | the draft |
| `save-draft` | `POST /drafts` | `type`* any shape; `data`* object; `entry`, `draft` integer; `locale` | the draft, or none where the route answers 204 |
| `publish-draft` | `POST /drafts/{id}/publish` | `id`* integer | the payload put live |
| `discard-draft` | `DELETE /drafts/{id}` | `id`* integer | none |
| `create-entry` | `POST /entries/{type}` | `type`* entry type; `data`* object; `locale` | the payload created |
| `update-entry` | `PATCH /entries/{type}/{id}` | `type`* entry type; `id`* integer; `data`* object; `locale` | the payload updated |
| `trash-entry` | `DELETE /entries/{type}/{id}` | `type`* entry type; `id`* integer | none |
| `save-global` | `PUT /globals/{type}` | `type`* global; `data`* object; `locale` | the payload written |

"Entry type" is any type with entries, a taxonomy included; "any shape" adds the globals. `where` is the object the
query string's `where` is the JSON text of; `sort` is the list the query string joins with commas; `path` is
`?uri=`; `data`, `locale`, `entry` and `draft` are the body's members of the same names. A tool takes the arguments
as its route takes the parameters, with every rule the route's section gives ("Listing", "Where", "Locales",
"Relations", "Paths", "Create", "Update", "Delete", "Globals", "Drafts", "Rich text", "Media", "Blocks"): the same
defaults (15 a page, depth 1, the default locale), the same caps, and **the same `data`, written exactly as the route
writes the body's** ("Create", "The data"; "Rich text", "Writing a document"; "Blocks"): every string stripped at both
ends and a blank one null, a blank required field refused, a block's fields in a content's `attrs` stripped too; the text
of a document, around and inside a content's blocks and in a document among a block's fields, kept as sent. A tool is a
route, not a second write path: an entry, global or draft it writes is the one the route would write, stamps, owner,
paths and all, and every other route reads it.

### Arguments

- An argument absent, or `null` where it is not required, is a parameter not given. An argument the tool does not
  take is ignored (`{"colour": "red"}` beside `get-entry`'s).
- `arguments: null` is not an object: -32602 ("JSON-RPC errors"), as for any `arguments` that is no object.
- Each argument has the JSON type the table gives: an integer is a JSON number with no fraction (`5` and `5.0`, as a
  create takes an id) within int64, a number past it being refused naming the argument; a string, an object and an
  array are those, an array argument (`sort`) holding only strings. A required one absent or `null`, or any of another
  type (`"abc"` or `1.5` as an `id`, `["article"]` as a `type`, `"deep"` as a `depth`, `"title"` as a `sort`, `null`
  as `data`), is a refusal naming it: a line `<argument>: <message>` for each (PHP: `Tool.php:60-76`, fixed with this slice). Never
  an internal error.
- Which refusal wins where a call has a mistyped argument and also another fault (nobody writing, say) is
  unspecified, as "One fault at a time".
- A string argument of a read tool is stripped and a blank one is not given, as the same value in the route's query
  string is (`locale: " en "` is `en`, `locale: ""` is no locale).

### A tool's result

A `tools/call` that names a tool and an object of arguments is answered **200 with a JSON-RPC result**, always,
whether the tool did its work or refused it:

- **A payload.** `structuredContent` is exactly the body the REST route answers the same caller for the same
  arguments, its 200 or 201 (for `list-types`, `{"types": <the route's data>}`). `content` holds exactly one item,
  `{"type":"text","text":<structuredContent as JSON>}`, its text parsing to `structuredContent` (how numbers are
  written is free). `isError` is `false` or absent.
- **None,** where the route answers 204 (`trash-entry`, `discard-draft`, a `save-draft` that leaves the draft
  changing nothing): `content` holds one text item, its text free (PHP: `Done.`); no `structuredContent`; `isError`
  `false` or absent.
- **A refusal,** where the route answers 401, 403, 404 or 422 (or 413, below): `isError: true`, `content` one or more
  text items whose text is not blank, no `structuredContent`. Where the route's 422 holds `errors`, the text is one
  line `<key>: <message>` for each key of `errors`, the same keys, messages free (`code: The code field is
  required.`; PHP: `Tool.php:37-52`); every other refusal's text is free. A refusal tells the caller nothing the
  route's refusal would not: nobody is told no more than its 401 says (PHP: `Operations::NOBODY`), the same
  refusal for a private type as for none, and a publish refused names no value of the draft ("Drafts",
  "Publishing").

The refusal's HTTP status is 200: the request was answered, and the model reads why. Nothing was written by a
refused call, as by a refused route.

### The tool listing

`tools/list` answers every caller, nobody included, all fourteen tools in one page: no tool is left out for a caller
who could not use it (the refusal says why), and `nextCursor` is absent (a `cursor` sent is unspecified; PHP pages at
15 and takes `per_page`). For each tool, fixed:

- `name`, as the table gives it.
- `inputSchema`: `"type": "object"`, `properties` holding exactly the tool's arguments, each with its `type` from the
  table (`integer`, `string`, `object`, `array`), and `required` naming exactly the required ones (absent or `[]`
  for `list-types`).
- The `type` property of every tool whose `type` the table says is an entry type, a global or any shape: `enum`,
  the handles of the types of that shape the caller may read (exactly what `GET /types` lists that caller), in that
  order; where there are none, no `enum`. `get-draft`'s `type` is a string; an `enum` there is free, and if given
  is every type the caller may read.
- Nothing in the listing names a type the caller may not read: to nobody, no private handle anywhere in its text,
  as in `/schema` ("Schema", "Who is told what").

Free: `title`, `description` (PHP's say what each does and that a write may need a capability), `annotations`
(PHP: `readOnlyHint` on the reads and `get-draft`, `destructiveHint` on `trash-entry` and `discard-draft`,
`idempotentHint` on `update-entry` and `save-global`), each property's `description` and other annotation keywords,
the tools' order, `outputSchema` (PHP gives none; one given takes every `structuredContent` the tool answers), and
`instructions` in `initialize`. The listing is computed for each request from the caller then, as `/types` is.

### Sizes

- A body of up to 1 MiB, 1048576 bytes, is taken. The Rust and Go apps answer a longer one **413**
  `{"message"}` and run nothing, as on REST ("Create", "The body"); PHP's own limit is the server's `post_max_size`.
- A document in `data` is taken as deep as REST takes it, at least 100 levels ("Rich text", "How deep"): the suite
  writes 47 quotes in each other over MCP. The Rust and Go apps take a body nesting up to 1000 arrays and objects (a
  document of about 495 quotes, the call wrapping `data` four levels deeper than REST's body does) and answer one
  nesting deeper **400** with -32600 and a null `id`, nothing run; REST takes 2048. Past 500 levels is unspecified for
  PHP, which reads fewer and answers -32700, but never a 500.
- No limit on calls per request (one) or per client beyond what the API's middleware sets: the Rust and Go apps
  answer no 429, a request waiting for its turn where more than 64 bodies are being read.

### What is not served

Sessions; SSE, on `GET` or in answers; batches; resources, resource templates and prompts with anything in them;
completions; logging; subscriptions; sampling, elicitation and roots; progress and cancellation (a
`notifications/cancelled` is a 202 like any notification); OAuth and its metadata; `stdio`. No tool restores,
deletes for good, uploads media, manages accounts, tokens or settings, or reads revisions: no REST route does.

### Status codes

| Status | When |
| --- | --- |
| 200 | a request answered: a result, a tool's refusal included, or a JSON-RPC error the app answers 200 |
| 202 | a notification, no body |
| 400 | a body that is not one JSON-RPC request ("JSON-RPC errors"); an `MCP-Protocol-Version` not served; 2026-07-28 headers or version; optionally the -32601 and -32602 errors |
| 401 | `Authorization: Bearer <secret>` naming no stored token, before anything ("Who the caller is") |
| 415 | a `Content-Type` that is not `application/json`, from the Rust and Go apps (a JSON-RPC -32600 body, `id` null) |
| 404 | optionally the -32601 error (PHP) |
| 405 | any method but `POST` |
| 413 | a body past 1 MiB, from the Rust and Go apps |

Never a 5xx. `Cache-Control` is free (PHP: `no-cache, private`).

### The fixture MCP

One new global, `slogan` (public, `line`: text, required, localized), which only `mcp.test.ts` writes, so the
other globals' first tests still find theirs unwritten. No new token or entry: the suite calls as nobody, as tokens
that see no internals (`viewer`), all of them (`admin`) and some under a denial (`restricted`), and writes as
`admin`, `admin_globals`, `writer` and `writer_drafter`, refused as `viewer`, `writer_edit_only`,
`writer_publish_only` and `admin_links`. It compares every tool's answer with its route's for the same caller:
every seeded entry of the types it reads at default and deepest depth in both locales, every listing and type
description, a path, the global it writes, and samples, pages and drafts it writes.

## Refusals

Every refusal is `{"message": "<text>"}` and nothing else, `Content-Type: application/json`
(`ApiController.php:126-143`). PHP with `app.debug` on adds the exception and its trace to the
framework's own 400 and 404, which is not copied. Message wording is not part of the contract; it is
non-empty.

| Status | When |
| --- | --- |
| 401 | a Bearer token that is not stored, on any API route; nobody naming a type it may not read, a private one or one there is not, on every route and tool that names a type: one answer for all of them, status, body and headers ("Access", "Nobody and what is not public") |
| 404 | `/types/{type}` or `/entries/{type}...` for a handle no type has, to a token; to nobody, only a public type of another shape (`Operations.php`, `type()`) |
| 404 | a `{type}` holding a NUL byte (`%00`, `a%00b`) is a handle no type has, the same refusal and a worded message (to nobody, the 401 above) (`Operations.php`, `type()`) |
| 400 | a path segment that is not valid UTF-8 (`%ff`, `a%ffb`, `%c3`), whichever route: refused before routing by Laravel's `ValidatePathEncoding` (`Http/Middleware/ValidatePathEncoding.php:20-29`). The message is the framework's (`Malformed URL.`) and the suite does not look at it |
| 404 | `/entries/{type}/{id}` where the type has no entry with that id in the locale read, including an id that belongs to another type (`Operations.php:81-86`) |
| 404 | `{id}` is not `[0-9]+`: `abc`, `-1`, `1.5`, `1e2`, `+101` never match the route (`routes/api.php:27`). The message here is the router's and the suite does not look at it |
| 422 | `page`, `perPage` or `sort` malformed or out of range, as above (`Operations.php:65-71`, `ApiController.php:183`, `ContentStore.php`) |
| 422 | `locale` that is not a content locale, on either `/entries` route (`ContentStore.php:1610-1623`) |
| 422 | `where` that is not JSON or not an object, or that names a key, operator or value the listing does not take, as under "Where" |
| 401 | a create by nobody, on any type there is or none ("Create") |
| 403 | a create by a token whose account, through it, lacks `edit` or `publish` of the type ("Create") |
| 413 | a create whose body is past 1 MiB, from the Rust and Go apps ("Create") |
| 422 | a create whose body, `locale` or keys are not taken, `{"message"}`; or whose values are not, with `errors` by field ("Create") |
| 401 | an update or delete by nobody, on any type there is or none, except where the entry is not there on a public type ("Update", "Delete") |
| 403 | an update by a token whose account, through it, lacks `edit`, `edit_published` or `publish` of the type, or `edit_others` on an entry not its own; a delete lacking `delete`, or `delete_others` on an entry not its own |
| 404 | an update or delete of an entry that is not there or is trashed; an update without a locale of an entry not written in the default locale ("Update", "Which entry") |
| 413 | an update whose body is past 1 MiB, from the Rust and Go apps |
| 422 | an update whose body, `locale`, keys or values are not taken, as a create's ("Update") |
| 404 | `/globals/{type}` for a handle that is no global (to nobody, only a public entry type or taxonomy); `GET` of a global not written in the locale read; a `PUT` without a locale of a global not written in the default one ("Globals") |
| 401 | `GET` of a private global by nobody; `PUT` of any global by nobody; either by nobody naming a private type or none ("Globals") |
| 403 | a `PUT` by a token whose account, through it, lacks `edit` or `publish` of the global ("Globals") |
| 405 | `POST`, `PATCH` or `DELETE /globals/{type}`; the message is not looked at ("Globals") |
| 413 | a `PUT` whose body is past 1 MiB, from the Rust and Go apps |
| 422 | a `PUT` whose body, `locale`, keys or values are not taken, as an update's; a `GET` with a bad `locale` ("Globals") |
| 422 | `depth` that is not a whole number, below 0, or deeper than the caller may read, on a read route ("Relations") |
| 422 | a relation written with a reference of the wrong shape, twice in a list, or to a target that is not there; `where` or `sort` on a relation it does not take ("Relations") |
| 403 | a create, update or delete of a term by a token whose account, through it, lacks `manage` of the taxonomy ("Taxonomies") |
| 422 | a terms field written with anything but a list of ids, an id twice, or a term that is not there or of another taxonomy; a required one left empty; `where` on a terms field with an operator but `=` and `in` or a value that is no term id; `sort` by a terms field ("Taxonomies") |
| 401 | every draft route by nobody, wherever a draft or entry is there to be refused, and wherever the type named is private or none ("Drafts", "Who may") |
| 403 | a draft saved, read or discarded by a token whose account, through it, lacks `edit` (and `edit_published` and `edit_others` where the draft's entry asks them), or published lacking `publish` (and `edit_others`), or published by a caller who does not see an internal field the draft holds ("Drafts") |
| 404 | a draft id that is not there or whose entry is trashed, to every caller; an entry with no draft; a draft read in a locale it has nothing in; `POST /drafts` whose body names no type or a handle no type has (to a token; nobody is 401), or an entry or draft that is not there ("Drafts") |
| 405 | any other method on `/drafts`, `/drafts/{id}` and `/drafts/{id}/publish` |
| 413 | a draft's save whose body is past 1 MiB, from the Rust and Go apps |
| 422 | a draft saved with a `type` that is not a string or is a taxonomy, an `entry` or `draft` that is not a whole number, both, or `entry` on a global, a bad `locale`, keys or values as an update's; read with a bad `entry` or `locale`, without `entry` on an entry type or with one on a global; published where a value, `required` included, is not taken ("Drafts") |
| 404 | `GET /path` where no entry the caller may read has that path in the locale read: none, a trashed one's, a private type's to nobody, a path written any other way ("Paths") |
| 422 | `GET /path` with a bad `locale` or `depth` ("Paths") |
| 405 | any method but `GET` on `/path` |
| 422 | a write or a draft's publish, of a routed type, whose placeholder value is no path segment, or whose path another entry holds, is past 255 characters or is answered by another locale or a route of the app's, `errors` keyed by the fields the patterns name or `uri`; a draft's save with a placeholder value that is no path segment ("Paths") |
| 422 | a rich text field, `content` included, written with anything but a document of the closed schema (a node type, mark, member or attribute not listed, nesting not allowed, a link whose href is not taken, a `block` node where no blocks are taken), or a required one left out, null or blank; `where` or `sort` on one ("Rich text") |
| 422 | the content of a type naming blocks written, saved or published with a block of a type its place does not name, a block or text where its place holds none, a block's `attrs`, `id` or `data` of the wrong shape, one id on two blocks anywhere in the content, a key its block does not declare, or a field value its field does not take (a required one left out, null or blank on a write or a publish, not on a draft's save); `errors` keyed by `content`, a place inside it allowed ("Blocks") |
| 422 | an image or file field written with anything but an id, or the id of an item the library does not hold, a trashed one, or one of a kind the field does not take, unless the field already holds it; a required one left out, null or blank; `where` on one with an operator but `=`, `!=`, `in`, `not_in` or a value that is no id; `sort` by one ("Media") |
| 403 | the media route's signed form with a signature or expiry missing, changed or past, or signed for another file; its body is not looked at ("Media", "The media route") |
| 404 | the media route for a name of no file it serves: no item, a restricted item's file at the public route, a trashed item's, an original, a copy not written, a name of another shape; the same answer for each well-formed name, not JSON, its body not looked at ("Media", "The media route") |
| 401 | `GET /schema` with a bearer token that is not stored; nobody is never refused it ("Schema") |
| 405 | any method but `GET` on `/schema` ("Schema") |
| 400 | `POST /mcp` with a body that is not one JSON-RPC request (not JSON, not an object, a batch, no `"jsonrpc":"2.0"`, a `method` that is no string, an `id` that is no string or integer), an `MCP-Protocol-Version` not served, or 2026-07-28 headers or a version not matching or not served; a JSON-RPC error body ("MCP", "JSON-RPC errors") |
| 401 | `POST /mcp` with a bearer token that is not stored, before the body is read; `WWW-Authenticate` names `Bearer`, its parameters free there ("MCP") |
| 405 | any method but `POST` on `/mcp` ("MCP") |
| 413 | `POST /mcp` with a body past 1 MiB, from the Rust and Go apps ("MCP", "Sizes") |

One fault at a time: where a request has several (an unknown type and `perPage=0`), which status
wins is unspecified. PHP's own order is parse `where` as JSON and whole numbers, then the `perPage` cap, then `page`,
then the type lookup, then `perPage` below 1, the locale, `where` and sorting, then the entry
(`Operations.php:65-73`, `ContentStore.php:142-153`).

A tool's refusal over MCP is no status: the call is answered 200 with an error result, whichever status its route
would have answered ("MCP", "A tool's result").

There is no 403 on any read route ("Access"); the draft routes are no reads, and the media route is no route of
the API: its 403 is a signature's. A create, an update, a
delete, a global's write and the draft routes check in their own order, under "Create", "Update",
"Delete", "Globals" and "Drafts"; a term's, as an entry's.

## PHP behaviour not copied

1. (Slice 10 specifies `content`; see "Rich text", "The implicit content". The suite no longer strips it.)
2. `required` on a PHP `Boolean` is "must be true on write" (`Boolean.php:46-54`, rule `accepted`),
   separately from the property's nullability. Here `required` is never null on a read, and `false`
   where a create leaves it out ("Create"); every required boolean of the fixture is PHP's plain
   `public bool`, which takes `false`.
3. With the site plugin and its public pages on, PHP answered the 404 for a bad id from the plugin's
   catch-all with `{"message":""}` (`packages/site/src/RenderController.php:28`, `34`), and the same
   catch-all turned other 404s and 405s around; fixed with slice 12, see 110. The suite does not look
   at a 404's message.
4. `FILTER_VALIDATE_INT` leniency (`+1`, ` 1`) for `page` and `perPage`.
5. `sort` given as an array (`sort[]=a`) is a 500 in PHP (`ApiController.php:49`); unspecified.
6. Which of several faults is reported first, as above.
7. A very large id (past `PHP_INT_MAX`) is a PHP type error; unspecified.
8. (Slice 8 specifies `depth`; see "Relations".)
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
15. (Slice 12 specifies where each locale is served; see "Paths", "Where each locale is served".)
16. Laravel's `bearerToken()` finds `Bearer ` anywhere in the header, takes what follows the last one
    and cuts it at the first comma: `Basic x, Bearer <secret>`, `xBearer <secret>` and
    `Bearer <secret>,junk` all authenticate. Such headers are unspecified; an app should not copy it.
17. `Bearer` followed by nothing, by a tab, or a secret padded with extra spaces: what PHP does depends
    on whether its web server strips trailing space. Unspecified, except that none may read more than
    nobody unless the secret is a stored one.
18. On MySQL, PHP's `mainstay:token` finds an account by an email spelled with other accents
    (`ádmin@example.test` mints for `admin@example.test`). An app must refuse it.
19. Two `Authorization` headers: unspecified.
20. `OPTIONS` is answered 200 by the framework without looking at the token; CORS is unspecified.
21. `depth` of a private type is judged before the 401 (a `depth` too deep is 422 to nobody).
    Unspecified ("Relations", "Reading: depth"). For `where`, see "Where", "Order of checks".
22. `where` values of the wrong JSON type are cast to the field's kind rather than refused: `"20"` and
    `true` for an integer or `id` (`true` is 1), `0` and the strings `"no"`, `"off"`, `"f"` for a
    boolean (`Boolean.php:79-86`), a number for text, any string for a stamp. Leniency; the suite sends
    none.
23. A fraction on an integer field or `id` is cut off, not compared: `{"views":10.5}` lists the
    entries with 10 views and `{"views":{"<":10.5}}` leaves them out (`Number.php:65-75`, `(int)` in
    `ContentStore.php:1974`). A bug; the contract refuses it (422), untested.
24. Numbers past what PHP holds: `1e400` becomes infinity and then 0 for an integer, so
    `{"views":1e400}` lists the entries with 0 views, and on MySQL `{"rating":1e400}` lists rating 0. On
    PostgreSQL a whole number outside the signed 32-bit range on an integer field
    (`{"views":{"<":2147483648}}`, `9223372036854775807`, in an `in` list too) is a **500**: the column is `integer` and the
    value is bound as it is. Unspecified.
25. Dates and moments in any form Carbon parses: `2026-3-5`, `2026-02-01 08:30:00`, no zone (read as
    UTC), `tomorrow` (relative to the clock), `2026-02-30` (rolled over to March 2). A month or day of
    00 with year 0000 (`0000-00-00`) is a **500 on PostgreSQL and MySQL** (Carbon turns it into the
    year -1). The contract takes
    two forms only, above.
26. Fractional seconds on a moment or stamp are cut off: `{"publishedAt":"2026-02-01T08:30:00.9Z"}`
    matches `08:30:00Z` (`Date.php:141`). A bug; the contract compares exactly, and the suite tests
    fractions only with `>` and `<=`, where cutting them off gives the same answer.
27. A blank string as null on fields that are not text (a number, boolean, date, moment) and on
    stamps; on a required `select` a 422.
28. `in` and `not_in` take any operand: a lone value is a list of one, `null` an empty list, an object
    its values (`(array)` in `ContentStore.php:1792`). The contract takes a JSON array only.
29. `where=[]` is no condition: PHP decodes `[]` and `{}` to the same empty array. A non-empty array
    is refused, as the unknown field `0`. The contract refuses both.
30. `where` given as an array (`where[views]=0`) is a 422 in PHP; unspecified.
31. A key named twice in one object (`{"views":1,"views":2}`): PHP takes the last; unspecified.
32. Which characters are stripped from the ends of `where` beyond ASCII whitespace: PHP's
    `TrimStrings` also takes a no-break space; unspecified.
33. On MySQL, text compares case- and accent-blind and ignores trailing spaces (`"MAPLE"`,
    `"maple "`, `"Eclair"` match); that is the collation, unspecified above, not a fault.
34. PHP sets no limit on the length of `where` or on how many conditions or values it holds; the
    limits under "Where", "Limits", are the Rust and Go apps' alone.
35. A string value holding NUL is bound as it is and answered. The contract refuses a non-blank one
    (422).
36. A whole number no double holds is compared as the nearest double (`Number.php`, `(float)`): with
    `9007199254740992` stored in a number field, `{"rating":9007199254740993}` finds it. The contract
    compares exactly.
37. A fullwidth digit in a date or moment value (`"２026-03-05"`) is a **500**. The contract refuses it
    (422).
38. On MySQL and SQLite an offset that carries an instant past the year 9999 breaks the comparison:
    `{"createdAt":{"<=":"9999-12-31T23:59:59-23:00"}}` lists nothing (PostgreSQL lists every entry).
39. Create takes values of the wrong JSON type and casts them (owner's decision: kept in PHP, refused
    by the contract, not tested): `"5"` and `true` (as 1) on an integer, `"1.5"` on a number, `1`,
    `0`, `"1"` and `"0"` on a boolean, and on a date or moment any string PHP's `date` rule parses
    (`2026-3-5`, `2026-03-05 10:00:00`, a date-time with no zone, read as UTC), a lower-case `t` or
    `z` included, and a number, read as a Unix time (`20260305` is `1970-08-23`).
40. A fraction too small for a double to keep is taken on an integer: `5.0000000000000000001` is 5
    and `1e-400` is 0, since PHP reads the nearest double. The contract judges the value as written
    (422).
41. PHP sends a double to the database as 17 digits of text. SQLite 3.40 reads some of those below
    about 1e-290 in magnitude one unit in the last place off (3.46 reads them exactly). Unspecified.
42. A number that is not a finite double (`1e400`, `-1e400`) on a number field without bounds is
    stored as 0 on SQLite and is a **500** on PostgreSQL and MySQL. The contract refuses it (422).
43. An integer outside the signed 32-bit range (`2147483648`) is stored on SQLite and is a **500** on
    PostgreSQL and MySQL, whose columns are 32-bit. The contract refuses it (422).
44. A moment past the year 9999 once its offset is applied (`9999-12-31T23:59:59-23:00`) is a **500**.
    The contract refuses it (422).
45. A string holding NUL inside is stored as it is on SQLite and MySQL and **cut at the NUL** on
    PostgreSQL (`"a\u0000b"` is stored as `a`). The contract refuses it (422).
46. A textarea past 65535 bytes on MySQL is a **500** (a `TEXT` column). The contract stores it whole
    or refuses it with 422.
47. `locale` given as a list or an object in a create's body is a **500** (`Operations.php:95`, a
    `?string` parameter). The contract refuses it (422).
48. A create's body is read from more than JSON: a form body (`application/x-www-form-urlencoded`,
    `data[title]=...`) is written, `text/json` and any `+json` type are read as JSON, and `data` and
    `locale` are taken from the query string where the body has none (Laravel's `input()`). The
    contract reads `application/json` only; the suite sends none of these but `text/plain` and no
    content type, which PHP refuses too.
49. A body past PHP's `post_max_size` (8 MiB by default) is dropped by PHP before Laravel runs; the
    built-in server then answers 200 with an HTML warning (`display_errors`), writing nothing. Up to
    that size PHP takes any body. The Rust and Go apps answer 413 past 1 MiB.
50. `template` (null, or a view the type renders with, `ContentStore.php:2197-2201`) is written by a
    create. The contract refuses it as an unknown key; it picks the Blade view a page renders with, which
    "Paths" leaves out. (`content` is a
    field since slice 10.)
51. A create's `locale` is judged before the caller is authorized: nobody sending `"locale":"de"` is
    answered 422, not 401. Unspecified, as under "Create", "Order of checks".
52. Writing a required internal field with no default needs a caller who sees it, or PHP answers 403
    (`ContentStore.php:2167-2169`). No API create reaches it, since creating needs the `edit` that
    shows internal fields.
53. The 403 names the first capability missing (`This needs publish_samples.`); wording is not part
    of the contract.
54. A create's media type spelled in another case (`APPLICATION/JSON`, `Application/Json`) is a 422:
    Laravel's `isJson()` looks for `/json` as written, so the body is not read. The Rust and Go apps
    accept it, media types being case-insensitive (RFC 9110); unspecified.
55. PHP also differs here, unspecified and not copied: a date `10000-01-01` stores `2000-01-01` and a NUL inside a date or time is accepted; `application/jsonx` and `application/json, text/plain` are read as JSON; `X-HTTP-Method-Override` and a form `_method` change the method (405); multipart with no boundary from nobody is a 200 holding a PHP warning.
56. An `{id}` past the signed 64-bit range on `PATCH` or `DELETE` (`/entries/sample/9223372036854775808`)
    is a **500**: the route's `whereNumber` takes it and `int $id` does not (`ApiController.php:72`, `77`).
    The contract answers 404; untested.
57. `locale` given as a list or an object in an update's body is a **500** (`Operations.php:100`, a
    `?string` parameter), as in a create (47). The contract refuses it (422); untested.
58. `"data":[]` in an update is read as `{}`: 200, changing nothing but `updatedAt`. The contract refuses
    a list as a create does (422); untested.
59. An update's `locale` is judged before anything else: nobody sending `"locale":"de"` to a private type
    is answered 422, not 401, and so is a token for an id that is not there. Unspecified ("Update",
    "Order of checks").
60. `locale` and `data` in an update's query string are read where the body has none (Laravel's
    `input()`), so `PATCH ...?locale=nl` adds or updates the `nl` translation. Unspecified; the suite sends
    none.
61. On SQLite, writes racing on one entry are **500s** ("database is locked") under Laravel's default
    `DEFERRED` transactions: the write's transaction reads before it writes, and SQLite refuses at once,
    without waiting, a reader that wants the lock another writer holds. Seen with four PHP workers; the
    built-in server's default one worker never races. The reference app sets
    `database.connections.sqlite.transaction_mode` to `IMMEDIATE` and `busy_timeout` to 10 s
    (`contract/php/bootstrap.php`), with which every race of the suite passes. A PHP site on SQLite with
    parallel workers and the default settings answers 500s; the contract allows none.
62. The leniency of 39 holds for an update too (`"5"` on an integer, `1` on a boolean, `2026-3-5` on a
    date), and `template` is writable as in 50. Not tested.
63. Every stored value is checked again on an update, given or not ("Update", "The data"): a value an
    older declaration took refuses the next update of any field, naming the stored field. Unspecified.
64. Deletes racing one another are all answered 204 where each found the entry before the first
    committed: the trash is a conditional `UPDATE` whose count PHP does not look at
    (`ContentStore.php:297`). The contract allows 204 or 404 for each, one 204 at least.
65. An update files a revision of what it replaced and names the caller as the entry's publisher
    (`published_by`, `ContentStore.php:1252-1274`). Neither shows in the API; revisions are a later slice.
66. The 403 names the first capability missing (`This needs edit_published_samples.`), and the 404
    names PHP's class (`Contract\Sample 7 is not there to write.`); wording is not part of the contract.
67. A global's `PUT` with `locale` given as a list or an object is a **500** (`Operations.php:118`, a
    `?string` parameter), as in a create (47). The contract refuses it (422); untested.
68. `"data":[]` in a global's `PUT` is read as `{}`: 200, changing nothing but `updatedAt`. The contract
    refuses a list (422); untested.
69. A global's `PUT` judges `locale` before anything else: nobody sending `"locale":"de"` is answered 422,
    not 401; so does its `GET` (`?locale=de` to nobody on a private global). Unspecified ("Globals").
70. The leniency of 39 and 62, and the faults of 43 to 46 (an integer past 32 bits, a NUL inside a
    string, a textarea past 65535 bytes on MySQL), hold for a global's `PUT` as for a create. Not tested.
71. PHP lets a global declare fields named `title`, `template` and `missing` (`ContentSchema.php:81-83`
    reserves them only on entries). The contract reserves them on every type, so a declaration moves
    between apps.
72. `depth` on `GET /globals/{type}` is judged before the 401, as on entries (21): nobody asking a private
    global with `depth=9` is answered 422. Unspecified.
73. A global's `PUT` reads `locale` and `data` from the query string where the body has none, as an
    update does (60). Unspecified; the suite sends none.
74. A global's write files a revision of what it replaced and names its publisher (65). Neither shows in
    the API.
75. A relation to one entry is declared nullable in PHP, required or not, so its `input` fragment admits
    `null` where it is required. Kept, as "Relations", "Declaring a relation" says; a payload never holds
    null there.
76. A relation id given as a string (`"5"`, `" 5 "`), in a write and inside `{"type","id"}`, is taken
    (Laravel's `integer` rule). The contract refuses it (422); untested.
77. `where` on a relation takes a string id (`{"author":"3"}`), reads a blank one as null, and refuses an
    id written with a point (`3.0`) that a write takes. It also takes `<`, `<=`, `>` and `>=`, comparing
    ids, and `sort` by a relation to one entry of one type orders by the id. The contract refuses strings,
    the ordering operators and the sort (422) and leaves `3.0` unspecified; untested.
78. A target that is not there is reported only when every other rule has passed, so a body with a bad
    value in one field and a missing target in another names only the first (`ContentStore.php:2236`,
    an `after` hook that returns on earlier errors). Allowed ("Relations", "Errors").
79. `errors` names the place inside a relation's value (`many.2`, `either.type`, `either.id`). The
    contract fixes only the field.
80. `depth` given as `+1` or ` 1` is taken (`FILTER_VALIDATE_INT`), as `page` is (4). Unspecified.
81. PHP takes `{"many":[1,1.0]}` and stores `[1,1]` (the apps answer 422), and answers 422 to `depth=00`, `depth=0003` and `depth[]=1` (the apps answer 200). Unspecified.
82. A terms field takes what a list relation takes leniently (76, 81): a string id (`"5"`), and a JSON
    object whose keys are `0`, `1`, ... (`{"0":1}`), which PHP reads as a list (the `list` rule). The
    contract refuses both (422); untested. The same object is taken on a list relation too, which
    "Relations" already refuses.
83. `[1, 1.0]` on a terms field passes the duplicate check, which skips an id written with a point. On
    SQLite and MySQL the pivot's unique index then keeps one row, `[1]`; on PostgreSQL the upsert names
    the row twice and the write is a **500** ("ON CONFLICT DO UPDATE command cannot affect row a second
    time", `ContentStore.php:2459-2461`). A bug. The contract refuses it as a repeat (422); untested.
84. `where` on a terms field takes a string id (`{"tags":"3"}`, inside `in` too), and a lone value or an
    object after `in` (`{"in":3}`, as 28). The contract refuses them (422); untested. `{"tags":{}}` is
    refused as "a list" (PHP decodes `{}` to an empty array); a 422 either way.
85. The 422 of a `sort` by a terms field names PHP's class (`Contract\Guide::$tags holds terms`), and a
    `where` on one with `!=` says the other operators "wait for something that needs them"; wording is
    not part of the contract.
86. The admin creates a term from a name typed into an entry's tag input, matching an existing term by
    the slug its name makes in any locale (`Http/Form.php:190-250`). Not in the JSON API; not part of the
    contract.
87. Laravel's `TrimStrings` and `ConvertEmptyStringsToNull` reach every string of a JSON body, so every
    string inside a document written over the API was stripped: `"Hello "` before a bold `"world"` was
    stored as `Hello`, `world`, a text node of whitespace alone was refused as having no text, code lost
    its indentation, and a root `" doc "` was read as `doc`. A bug (the admin posts its document as one
    JSON string, which is stripped only at its ends). **Fixed in PHP** for this slice:
    `ApiController::documents()` takes each rich text field's document from the body as sent
    (`Http/ApiController.php:154-188`), for creates, updates, global writes and drafts. The content of
    a type naming blocks, whose blocks' data are fields of their own, was left stripped whole; slice 14
    settles it (123).
88. A member a node or mark does not take was stored and answered (`{"type":"paragraph","onclick":"..."}`,
    a member beside the root's, `text` on a paragraph, `{"type":"strong","style":"..."}`), and `null` for
    `attrs`, `content` or `marks` was read as left out and stored as null. **Fixed in PHP**
    (`Document.php`: `MEMBERS`, `member()`), so the schema is closed and the suite tests it.
89. `Document::linkable` looked for a scheme only before the first `/`, `?` or `#`, so a character reference
    got a `javascript:` link through: `&#106;avascript:alert(1)` (its `#` read as a fragment's) and
    `javascript&#58;alert(1)`, `javascript&colon;alert(1)` (no colon at all). Each is `javascript:` to an HTML
    renderer that writes an href without escaping `&`; PHP's own renderer escapes it, but the API served
    the href to every other reader. **Fixed in PHP**: an `&` before the first `/`, `?` or `#` is refused
    unless the href begins with one of the four schemes (`Document.php:170-184`). The editor's own check
    (`packages/editor/src/schema.ts:17-21`) is unchanged and still takes such an href, which a save then
    refuses with a 422.
90. A JSON object and a list are one PHP array: an empty `attrs` is answered `[]`, `"attrs":[]`,
    `"content":{}` and `"marks":{}` are taken, and an object keyed `0`, `1`, ... where a list goes
    (`"content":{"0":{...}}`) is taken and answered as the list. The contract: `attrs` is an object, `content`
    and `marks` are lists, a non-empty one of the other shape is a 422 (untested); how an empty one of
    either shape is taken and answered is unspecified.
91. On MySQL a document nesting more than 100 levels (`JSON_DEPTH`) was a **500** ("The JSON document
    exceeds the maximum depth"). **Fixed in PHP**: it is a 422 naming the field (`ContentStore.php`,
    `validate()`). PHP takes it on PostgreSQL and SQLite. The contract takes up to 100 and leaves deeper
    unspecified, never a 500; untested past 100.
92. On MySQL a listing of a type one of whose entries holds a document larger than the server's
    `sort_buffer_size` (256 KiB by default) was a **500** ("Out of sort memory"): MySQL 8 sorts the
    listing's whole rows, JSON columns included. **Fixed in PHP**: on MySQL a listing sorts the ids
    alone and reads their rows after (`ContentStore.php`, `sortable()`).
93. A document is checked as a whole and the first fault named in the message, with its place
    (`content.0.content.1`); `errors` holds the field's name alone. Allowed ("Writing a document").
94. An href holding `"`, `<`, `>`, spaces or a backtick is taken where its scheme is (`https://x/" onmouseover="..."`).
    Kept: an href is a URL to escape into an attribute, not markup made safe ("Rendering").
95. `type` given as a list or an object in a draft's save is a **500** (`ApiController.php:113`, an array
    cast to a string); a number or a boolean is read as the handle it casts to (`5`, `1`) and is a 404.
    The contract refuses every `type` that is not a string (422); untested.
96. `locale` given as a list or an object in a draft's save is a **500** (`Operations.php:144`, a `?string`
    parameter), as in a create (47). The contract refuses it (422); untested.
97. `entry` and `draft` are read with `FILTER_VALIDATE_INT` (`ApiController.php:241-250`): `"7"`, `" 7"` and
    `true` (as 1) are taken. The contract takes JSON numbers only (422); untested.
98. A draft id past the signed 64-bit range (`/drafts/9223372036854775808`) is a **500** on every draft
    route, as an entry's is on a write (56). The contract answers 404; untested.
99. A required `integer` or `number` a draft held empty (`null` or blank) was kept as `0` and
    **published as `0`** where its `min` allowed: `{"weight":null}` saved to a `sample` draft published
    `weight` 0, which an update refuses with a 422. A bug, fixed in the package with this slice: a draft
    holds a required field left empty as empty, and publish refuses it (422 naming the field).
100. A draft's save takes the leniency of 39 and 62 (`"5"` on an integer, `1` on a boolean, `2026-3-5` on a
    date), `template` (50), and `"data":[]` read as `{}` (58), which starts an empty draft of a new entry.
    Not tested.
101. A draft's save reads `type`, `entry`, `draft`, `locale` and `data` from the query string or a form body
    where the JSON body has none (Laravel's `input()`, as 60). Unspecified; the suite sends none.
102. The 403 names the capability missing (`This needs edit_samples.`), so a token that may not reach a
    draft learns its type from the wording; wording is not part of the contract.
103. A document a draft holds is kept with every object's members sorted by name
    (`ContentStore.php:1408-1420`, `canonical()`), so a draft's read and the publish answer it with
    `{"content":[...],"type":"doc"}` member order. Member order is not part of the contract; nodes and
    marks keep their order.
104. A draft's save with a lone surrogate is a 404 (the body is not read), and a member named twice is
    taken as its last. The contract answers 422 ("Drafts", "Saving"); untested by the suite.
105. An added locale with no field that is written live since is still listed in `locales`, with `[]`, until
    the next save. The contract drops it; untested by the suite.
106. A publish refused for a relation or term trashed since the save named its id in PHP ("names
    sample 26, which is not there"), which a caller who may publish and not read the draft saw. A leak,
    fixed in the package with this slice: a refused publish over the API names the fields only.
107. A save naming the entry, racing the publish of its draft, compares its values with what was live before
    the publish and may start a new draft holding values equal to what the publish just wrote live.
    Allowed ("Drafts", "Concurrent saves and publishes"); the next save or publish settles it.
108. `uri` given as a list on `GET /path` (`uri[]=/news/hello`) was a **500** (`ApiController.php`, a list
    cast to a string). A bug, fixed in the package with this slice: no path is a list, so it finds nothing,
    a 404 after `locale` and `depth` are judged; the suite tests it.
109. A `uri` that is not valid UTF-8 (`%ff`) on `GET /path` was a **500**: the 404's message repeated it and
    could not be encoded as JSON (as 11). A bug, fixed in the package with this slice: it finds nothing, a
    404; the suite tests it.
110. The site plugin's catch-all, which renders the public pages, took every `GET` no other route takes, the
    API's paths included. So the router answered any other method on a path no API route takes **405**
    rather than 404 (`PATCH /entries/sample/abc`, `DELETE /entries/sample/-1`, `POST /drafts/abc/publish`,
    `PUT /globals`); a `GET` there got the catch-all's 404 `{"message":""}`, or a `301` to an HTML page where
    the path ends in `/`; and `GET /drafts/1/publish` was that 404, not a 405. A bug of the site, fixed in the
    package with this slice: the catch-all leaves every path under the API's prefix to the API, on every host
    (`site/SitePlugin.php`), and a page's path there is refused as one something else answers ("What a path
    may not be", 4). The reference app loads the plugin as shipped, and the suite holds PHP to the
    contract's 404s and 405s.
111. A global may carry `#[Route]`: it builds no path, yet its description says `"routed":true`
    (`Operations.php:190`, `ContentStore.php:2438`). The contract: a global declares no route.
112. A path refusal names the path and its locale to a caller who may read the type (`The path /news/hello is
    already taken in en.`), and the 404 of `GET /path` repeats the path asked; wording is not part of the
    contract.
113. A placeholder field's `input` fragment does not say that it takes path segments only (no JSON Schema
    `pattern`). Kept: the description is the same as an unrouted type's but for `routed`.
114. A publish writes PHP's locales one after another and builds every path after each
    (`ContentStore.php:675-710`), so it is refused for a path the draft passes through: a shared field moved
    by the first locale's write can collide in a second locale whose own field the next write moves. The
    contract judges only the paths the publish ends at ("Paths", "Building a path"); untested by the suite.
115. PHP holds every write to the path of every locale the entry is written in, and builds none outside a
    write. So an entry from before its type had a route refuses any update while one of its locales cannot
    have its path, and two such locales cannot be put right one at a time. See "Paths", "Entries without a
    path"; untested by the suite, which cannot change a declaration.
116. An image or file field takes a string id (`"11"`), as 39 and 62 take a string on an integer, and an id with a
    fraction too small for a double (`11.0000000000000000001`). Refused by the contract (a value must have the
    field's JSON type, the owner's decision); not tested.
117. `where` on an image or file field compares the column with whatever it is given, cast to a whole number: `"11"`
    and `11.0` find item 11, `"abc"` finds what holds id 0 (nothing), `true` what holds id 1, `0` and `-1` nothing;
    and `<`, `<=`, `>`, `>=` compare ids, as `sort` orders by them (`ContentStore.php:2008-2028`, `1938-1956`). The
    contract holds an image or file field to a relation's rules (422 for each, `11.0` unspecified); not tested.
118. (Slice 13 requires a copy's `Content-Disposition` to be `inline` alone; see "Media", "The media route". PHP,
    which named the image's upload name there, was changed to match.)
119. A PHP host whose GD writes no AVIF answers `avif: null` and serves no AVIF copy; one whose GD writes no WebP
    copies in the original's own kind (JPEG, or PNG for every other), which `src` and `webp` then name, `webp`
    being null (`Library.php:542-548`, `Media.php:258-264`). The contract has both formats always; the reference
    app, its CI job and the Rust and Go apps write both.
120. The media route falls back to `mainstay.media.legacy_disk` (`public` by default), an earlier install's disk,
    for a name not on the media disk (`MediaFileController.php:122-143`): an upgrade path, not copied; the reference
    app sets it to null, so it serves only what it wrote.
121. A copy of a size no field declares any more, and the admin's 640-wide preview of every image
    (`<hash>-640.<format>`, `Library.php:206-209`), are served at the public route, whose name check
    does not ask whether a size is declared (`MediaFileController.php:97-104`). The contract lets an app answer
    such a copy 404 ("Media", "The media route"), which the Rust and Go apps do; the suite asks for neither.
122. A trailing `/` after a file's name is the same file (the router strips it), and `HEAD` and `Range` are
    answered as for any file (`206`). Unspecified.
123. The content of a type naming blocks was stripped whole by `TrimStrings` and `ConvertEmptyStringsToNull`, which 87
    fixed for every other document: `"Hello "` before a bold word lost its space inside such a content, a text node of
    whitespace alone was refused as having no text, code lost its indentation, and a rich text field in a block's data
    was stripped the same way. Lost data, **fixed in PHP** with this slice: `ApiController::documents()` takes such a
    content as sent and only each block's `attrs` as stripped, a rich text field in them as sent again
    (`Http/ApiController.php:207-276`); `ApiTest::a_content_naming_blocks_keeps_its_text_as_sent_and_strips_its_blocks_fields`
    holds it, and the suite tests it ("Blocks", "Writing blocks", "Strings").
124. A block's data takes the leniency of 39 and 116 (`"2"` on an integer or number, `"1"` and `1` on a boolean, a date
    as `2026-3-5`, a number read as a Unix time, a moment with no zone or with an offset converted, a string relation or
    media id) and a string holding NUL inside it. The contract refuses each (a value must have the field's JSON type, the
    owner's decision); not tested.
125. A block's `"attrs": []` is read as an object with no type (422), as 90 takes an empty list for an object; a block's
    `content` given as an object keyed `0`, `1`, ... is read as the list. Unspecified; untested. (`"data": null`, `[]`
    and a blank string as `{}` are the contract, "Blocks".)
126. One id given to two blocks that are not side by side (a block and one inside it, or blocks in two grids) was
    stored for both, and every read answered the later block a new ULID, a different one each read, so no read showed
    the id stored and a write giving back a read stored yet another. The owner decided one id is one block's in the
    whole document: **fixed in PHP** with this slice, a 422 keyed by the later block's id and nothing written
    (`Content.php:68-145`, which replaces `distinct:strict` among siblings); a content stored before still reads, and a
    write leaving it as stored is refused ("Blocks", "Reading blocks"). `ContentTest::one_id_is_one_blocks_anywhere_in_the_content`
    holds it, and the suite tests the refusal at every depth ("Blocks", "Writing blocks", "Ids"). PHP's
    `mainstay:schema:check` and `mainstay:sync` report such a stored row as one its field refuses, as they do every
    stored value a save would refuse.
127. PHP names blocks only for a type with a page, a route or the admin's `HoldsPage` (`Mainstay.php:917-921`), and also
    for a routed taxonomy and a global edited as a page (the parts plugin). The contract names blocks on entry types
    only and lets the other apps take them on any entry type; nothing of it shows over the API.
128. A stored block whose field (other than rich text) holds what it cannot read fails the whole read
    (`Blocks.php:210-253`, an uncaught `InvalidArgumentException`: a 500); a stored block with no `id` is answered a new
    ULID on every read. Only a database edited around the app holds either; unspecified. A block whose `data` is not
    an object or whose `id` is not a string, and a stored rich text value that is no document anywhere (a column, a
    draft, a block's data, unparsable text among them), were a 500 too: the owner decided they read as the Rust and
    Go apps read them, **fixed in PHP** ("Rich text", "Reading"; "Blocks", "Reading blocks"). A required rich text
    field reads null there too, as the owner decided: the API answers null while the typed property, which cannot
    hold null, stays unset for a PHP site's own templates. `ContentTest`, `RichTextTest` and `ApiTest` hold it.
129. A required rich text field's property in `/schema` refused null (`{"type":"object",...}`), while every read answers
    such a field null where it stores no document, as the owner decided with slice 14 (128): the seed's essay 1 read by
    any caller failed the schema it was handed. A schema refusing what the API gives, **fixed in PHP** with this slice:
    `RichText::payloadSchema()` admits null whether or not the field is required (`Fields/RichText.php:98-108`), its
    `input` (what a write takes) unchanged; `ApiTest::a_required_rich_text_field_holding_no_document_reads_as_null_and_one_the_caller_may_not_see_stays_out`
    holds it, and the suite tests it ("Schema", "Each field type"). `mainstay:typescript` writes such a field `| null`
    now, as the payload is.
130. PHP's definitions admit null for `createdAt` and `updatedAt`, any string for `locale` and `uri`, any size name in an
    image's `sizes`, and describe a document's nodes by their type alone, a block's data not at all (`Api/Schema.php:45-50`,
    `73-135`). No payload holds what that admits beyond the contract; the contract leaves how narrow each is to the app
    ("Schema", "A type's definition", "Each field type").
131. A reference to several types named its targets' handles, a private type's included, to nobody (`Relation.php:255-266`),
    in `/schema` as in `input`: `link.either`'s `enum` was `["sample","scrap"]` to every caller. The owner decided that a
    relation to several types names only the targets the caller may read, in `/schema` and in `input`. A read still hands
    nobody the reference to a private target, `{"type":"scrap","id":3}`, and the closed vocabulary takes that string only
    by naming it, so to a caller who may not read every target the reference's `type` is any string in both
    (`{"type":"string"}` in `input`), and stays the `enum` of `to` for one who may read them all. An `enum` of the public
    targets alone would refuse what a read hands out. **Fixed in PHP** (`Relation.php:267-291`, `Mainstay.php:495`,
    `Operations.php:194-198`); `ApiTest::a_relation_to_several_types_names_only_the_types_the_caller_may_read` and
    `RelationTest` hold it, and the suite asserts that nobody's `/schema`, `/types` and every `/types/{type}` it reads
    name no private handle anywhere in their text, that nobody's schema and `input` take the reference to a private
    target, and that every token is still told each target ("Schema", "Who is told what").
132. Each definition's `title` is the PHP class's base name (`Schema.php:56`), which the other apps have no counterpart for;
    free. PHP's own definitions are `Media`, `File` and `Node`; free beyond starting with a capital.
133. PHP answers `HEAD /schema` as a `GET` without the body (the router) and adds `Access-Control-Allow-Origin: *` to every
    API answer the reference app serves. Unspecified, as on every route.
134. A JSON-RPC error for a request whose `id` cannot be read leaves `id` out (`JsonRpcResponse::error`, laravel/mcp),
    where JSON-RPC 2.0 writes `"id": null`. The contract asks for `null`; the suite takes either, so PHP passes.
135. A write over MCP stored its strings as sent: `"  Spaced  "` was stored with its spaces, where `POST /entries/sample`
    stores `"Spaced"` ("Create", "The data"), and a block's attrs kept their spaces too. The REST routes have Laravel's
    `TrimStrings` and `ConvertEmptyStringsToNull` run over their JSON body; laravel/mcp reads the raw body. The owner
    decided an MCP write strips as REST does. **Fixed in PHP** with this slice: the write tools (`create-entry`,
    `update-entry`, `save-global`, `save-draft`) take their `data` through `Tool::written()` (`Tool.php:81-84`), which
    runs the same two middleware over it and puts each document back by the one rule REST's controller now shares
    (`Http/StrippedData.php`; `ApiController.php:198-203`). The chat calls the same tools, so its writes strip too.
    `McpTest::create_entry_strips_strings_as_rest_does_and_keeps_documents_as_sent` and its three siblings
    (`update_entry_`, `save_global_`, `save_draft_`) hold it, and the suite tests it ("MCP", "The tools").
136. An integer argument given as a string of digits (`"5"`) or as `true` is taken (Laravel's `integer` rule, which
    `Tool.php:60-76` applies), and then cast; the contract refuses every argument of another JSON type, as the Rust and
    Go apps do. The suite sends none.
137. PHP advertises the `resources` and `prompts` capabilities and answers their lists empty, answers `resources/read`
    and `prompts/get` -32602, and answers `subscriptions/listen` (2026-07-28) with a `text/event-stream` holding an
    acknowledgement and an empty result, on either family. Unspecified ("MCP", "Methods").
138. The 401 on `/mcp` carries `WWW-Authenticate: Bearer realm="mcp", error="invalid_token"` (laravel/mcp's
    `AddWwwAuthenticateHeader`), where every REST route's is the bare `Bearer`. The contract asks only for the `Bearer`
    scheme there.
139. Every result carries `resultType`, `_meta["io.modelcontextprotocol/serverInfo"]` and, on lists, `ttlMs` and
    `cacheScope` (laravel/mcp 1.1.2's 2026-07-28 members), in the initialize family too; free. `initialize` echoes
    `2025-03-26` and the `MCP-Protocol-Version` header takes it; unspecified.
140. `tools/list` pages at 15 tools and takes a `per_page` parameter of laravel/mcp's own; the fourteen fit one page.
    A fifteenth and sixteenth tool would page. The contract asks one page.
141. A request lacking `Accept: application/json, text/event-stream` or `Content-Type: application/json` is served;
    unspecified for `Accept`, which the Rust and Go apps do not look at either, and unspecified for `Content-Type`,
    which they refuse with 415 ("The endpoint").
142. Past `post_max_size` (8 MiB in the reference app's PHP) PHP's built-in server prints a warning, reads an empty body
    and answers it `200`; nothing is run. The Rust and Go apps answer 413 past 1 MiB.
143. Fixed in PHP with this slice, both found by the contract: a body that is JSON but no object or list (`5`, `null`,
    `"ping"`) was a **500** (`JsonRpcNotification::from()` given a scalar, a `TypeError` reported to the log), now 400
    and -32600 (`Server.php:51-65`); and an argument of another type than its schema's (`"depth": "deep"`, `"type":
    ["article"]`, `"locale": 5`, `"path": {}`) reached the operations as a `TypeError` or "Array to string conversion",
    answered "An internal server error occurred." and reported, now a refusal naming the argument
    (`Tool.php:60-76`; every tool passes its request to `answer()`). `McpTest::json_that_is_no_message_is_an_invalid_request`
    and `McpTest::an_argument_of_another_type_than_its_schema_says_is_refused_by_its_name` hold them; the chat, which
    calls the same tools, gets the refusal too.
