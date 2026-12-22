# Entry lists and the trash, slice 19

A type's list in the admin and its trash: what rows each holds and in which order, its columns, search, filter, sorting,
paging and language, the actions on a row and on a selection, moving an entry to the trash, restoring it and deleting it
for good, who is offered and allowed what, the empty screens, the messages, and how the shared script's hooks on these
pages are worked. `contract/suite-admin` checks it over HTTP and mounts the served script on the pages ("How the lists
are tested"). Parity is judged as `admin-frame.md`, "What parity means for a page", says: hooks and data, not markup;
classes are not compared. Every page here is a frame page and holds what `admin-frame.md`, "Every signed-in page", asks.

Read off the PHP package: `src/Http/EntryController.php` (`index`, `trashed`, `list`, `trash`, `trashMany`, `restore`,
`destroy`, `type`), `resources/views/entries.blade.php`, `components/locales.blade.php`, `components/notices.blade.php`,
`missing.blade.php`, `routes/admin.php`, `packages/ui`'s `EntryList::shape`, `pager`, `checkbox`, `dialog`, `dropdown`,
`date-text` and `status-chip` components and the behaviour layer `packages/ui/src/js/entry-list.ts` and `dialog.ts`,
`src/Policies/EntryPolicy.php` and `TermPolicy.php`, `src/Navigation.php` (`writes`), `src/Database/ContentStore.php`
(`delete`, `restore`, `destroy`). Citations are `file:line` in `packages/cms` unless they name another package.

Three choices below are the owner's and open (see the report of slice 19); this file is written with the recommended
answer to each, marked **(D1)**, **(D2)** and **(D3)**, so that it changes only there if the answer differs.

## Routes

| Route | For | Answer |
| --- | --- | --- |
| `GET <admin>/<handle>` | an account that may open the type | an entry type's or a taxonomy's list ("The list"); a global's form (slice 20) |
| `GET <admin>/<handle>/trash` | an account that may open the type | its trash ("The trash") |
| `POST <admin>/<handle>/trash` | an account that may open the type | the selection moved to the trash ("Moving a selection") |
| `POST <admin>/<handle>/<id>/trash` | an account that may open the type | one entry moved to the trash ("Moving one entry") |
| `POST <admin>/<handle>/<id>/restore` | an account that may open the type | one entry back from the trash ("Restoring") |
| `POST <admin>/<handle>/<id>/destroy` | an account that may open the type | one entry deleted for good ("Deleting for good") |

PHP: `routes/admin.php:95-107`. `<handle>` is a type's handle; `<id>` one to 18 decimal digits. Each `POST` needs the form
token (`identity.md`). To a guest every route here is `identity.md`'s `302` to `<admin>/login`, and a `POST` without the
form token its `419`, before anything else.

**The not-found** (`admin-frame.md`, "The not-found"), alike to the byte with a path no screen has once the form token is
taken out, answers every route here, any method, for: a handle no type has; a type the account may not open ("Who may
do what"); a global's `trash`, `<id>/trash`, `<id>/restore` and `<id>/destroy`; an `<id>` that is not one to 18 decimal
digits; `GET` of a path that takes only a `POST` (`<admin>/<handle>/<id>/trash`, `/restore`, `/destroy`). Its navigation
has no current item, under a type's address too (PHP fixed, "PHP behaviour not copied", 5). The entry forms behind
`<admin>/<handle>/new` and `<admin>/<handle>/<id>`, which the list links to, are slice 20's; until then an app may answer
them with the not-found.

## Who may do what

Each judged on the account as `identity.md`, "Accounts and roles", says (rules 1 and 3 of the API's "What each caller
reads", no token in between, a denial of either form beating everything), with the API's capability names: for an entry
type `<verb>_<plural>` or `<verb>_entries`; for a taxonomy `manage_<plural>` or `manage_terms`. An entry is the account's
**own** where its owner is that account; one with no owner, as every seeded entry, is someone else's.

| Action | Entry type | Taxonomy |
| --- | --- | --- |
| open the list and the trash (both screens, every `POST` here reaching the action) | `edit` | `manage` |
| Move to trash (one, or a row of a selection) | `delete`, and `delete_others` for someone else's | `manage` |
| Restore | `delete` and `publish`, and `delete_others` for someone else's | `manage` |
| Delete for good | `delete`, and `delete_others` for someone else's | `manage` |

PHP: `Navigation.php:168-179` (`writes`: `create` or `viewInternal`, both `edit` or `manage`), `EntryController.php`
`type()`, `Policies/EntryPolicy.php:66-80`, `Policies/TermPolicy.php`. "Open" is the navigation's rule for groups 2 and 5
(`admin-frame.md`), so a type is offered exactly where its screens open. Moving to the trash is the API's `DELETE` and asks
what it asks (`content-model.md`, "Delete", "Who may delete"); restoring and deleting for good have no API route yet, and
ask what the layer asks of them. The admin offers what the API would allow the account.

**Offered** means drawn: a row's menu holds an action only where the account may take it on that entry. **Allowed** is
judged again when the form is posted, whatever was drawn.

## The list

`GET <admin>/<handle>` of an entry type or a taxonomy. The frame, the type's navigation item current; `<title>` the type's
plural in words ("The navigation", `admin-frame.md`) followed by ` · Mainstay` (`Articles · Mainstay`); breadcrumb one
crumb, that label, current.

### Query

The list reads its state from the query string, and every link it draws carries the rest of that state (**D1**: its own
parameters, not the API's `where` and `sort`):

| Parameter | Values | Absent or anything else |
| --- | --- | --- |
| `locale` | a configured content locale | the default locale (the seed's first, `en`) |
| `query` | text, trimmed as `identity.md` trims an email | no search |
| `status` | `All`, `Published`, `Changed`, `Draft` | unspecified (PHP: matches no row); absent is `All` |
| `field` | `title`, `status`, `author`, `modified` | `modified` |
| `direction` | `asc`, `desc` | `desc` |
| `page` | a positive whole number in decimal digits | page 1; a page past the last is the last |

A parameter given more than once or with brackets (`query[]=x`) is unspecified; PHP reads `key[]` as absent and a repeated
plain key as its last value. A `page` that is not plain decimal digits (`2.5`, `1e3`, ` 2`, `-1`) is unspecified beyond
never being an error; a page past the last, however large, is the last. No parameter is ever refused: the list answers `200`.

### Rows

One row per entry of the type that is not in the trash, in every locale (PHP: `EntryController::list`, `find()` in each
locale at depth 0):

- **shown in the chosen locale**: its title there, or, where it has no row in that locale, its title in the first
  configured locale it has, the row then marked **missing** ("The row").
- **Drafts** are slice 23's: until then every row is an entry, its status `Published`. PHP also lists each draft the
  account may update, as a row of its own (`Draft`, an entry not published yet) or by marking its entry's row
  (`Changed`); the seed has none.

**Search** (`query` not empty) keeps the rows whose shown title, or author name, contains it, letter case ignored
(**D2**: Unicode lowercase on both sides; whether a decomposed accent matches a composed one is unspecified, PHP folds both
to NFC where ext-intl is installed). The title searched is the one shown, so a Dutch title is not found from the English
list. **Filter** (`status` other than `All`) keeps the rows of that status.

**Order** by `field` in `direction`, then paged:

- `title`, `author`, `status`: as text. **D2**: titles that differ only in letter case, or only in ASCII letters,
  compare ignoring case, in ASCII letter order (`Alpha`, `beta`, `Gamma`); where else a character falls (an accented
  letter, another script, punctuation, an empty title, no author) is each app's own. PHP orders by ICU's `en` collation
  where ext-intl is installed (the reference app has it) and by `strcmp` otherwise.
- `modified`: by the instant ("The row"), earliest first for `asc`.
- **Ties** keep one order in both directions: first the rows the chosen locale has, by id ascending, then the missing
  ones, by id ascending. `desc` reverses the comparison, not the ties. So the pages of one query never repeat or skip a
  row. PHP: `find()` reads in id order (`ContentStore.php:1717`), the rows of the chosen locale first, and
  `EntryList::shape` sorts stably.

**Paging**: **20 rows a page**, fixed (no parameter). The page count is the rows after search and filter divided by 20,
rounded up, at least 1.

### The screen

What the list holds beside the frame (PHP: `entries.blade.php`):

- **Language**: `<nav aria-label="Language">` holding one `<a href>` per configured content locale, in their order, its
  text the locale's code, its `href` this screen with `locale` set to that code, every other parameter kept but `page`
  (left out); the chosen one with `aria-current="true"`. Only where more than one locale is configured (the fixture has
  `en` and `nl`).
- **Trash**: an `<a href>` with the text `Trash` to `<admin>/<handle>/trash`, carrying `locale` where it is not the default.
- **New**: an `<a href>` with the text `New ` and the type's label in lower case (`New blog post`, `New tag`: the label of
  the command centre's `Create` item, `admin-frame.md`), to `<admin>/<handle>/new`, carrying `locale` where it is not the
  default. Every account that may open the type may create in it (`create` is `edit`, or `manage`).
- **Search**: a `<form method="get">` holding `<input type="search" name="query">` with an accessible name (`aria-label`)
  and the current query as its value, and, as hidden inputs, the other parameters in force but `page` (`status` where not
  `All`, `field`, `direction`, `locale` where not the default), so submitting it searches and keeps them. Its action is
  this screen (absent, or this screen's address).
- **Status filter** (entry types only, not taxonomies): four `<a href>`, with the texts `All`, `Published`, `Changed` and
  `Draft`, each to this screen with that `status` (`All` leaving it out or giving `All`) and `page` 1, the one in force
  with `aria-current="true"`.
- **The table**: one `<table>` with an accessible name, the type's plural in words (`aria-label="Articles"`). Its header
  row holds a `<th scope="col">` per column, in this order: the selection column ("The selection"), `Title`, `Status`,
  `Author`, `Last change`, then the actions column. A column's heading is its `<th>`'s label (white space collapsed,
  `aria-hidden` left out) and begins with that word; the selection and actions columns' labels are each app's own. Each
  of the four named columns' `<th>` holds one `<a href>`, its sort link: this screen with `field` the column's key
  (`title`, `status`, `author`, `modified`), `direction` `desc` where that column is in force ascending and `asc`
  otherwise, `page` 1, the rest kept. The column in force carries `aria-sort`, `ascending` or `descending`; no other
  does.
- **Rows**: each row of the page a `<tr data-entry-row>` of the table's body, in order, its cells (`<td>`, or `<th>`)
  aligned with the header's columns ("The row"). A query that leaves no row draws the table with no `[data-entry-row]`
  and a message (wording each app's own: PHP `Nothing matches that search.`).
- **The pager**, after the table: the text `<first>–<last> of <total>` (U+2013 between the numbers: the 1-based positions
  of the page's first and last row among the rows after search and filter, and their count), or `No results` where none
  is left; an `<a href aria-label="Previous page">` to this screen at the page before, only where there is one, and an
  `<a href aria-label="Next page">` likewise. Where there is no such page an app may draw an element with that label that
  is no link (PHP: a `<span aria-disabled="true">`). PHP: `packages/ui`'s `pager`.

All of it inside one element `[data-entry-list="<handle>"]`, but the language, trash, new, search and status links, which
may be anywhere on the page ("The selection").

### Empty

Where the type has no entry outside the trash, in any locale, whatever the query: no table, no `[data-entry-list]`, no
search form, no status filter, no pager; the language links, Trash and New are drawn; and a message saying the list is
empty (wording each app's own: PHP `Nothing here yet`).

## The row

Each `[data-entry-row]`, cell by column:

- **Selection** (the list only): `<input type="checkbox" data-select-row value="<id>">` with an accessible name
  (`aria-label`, PHP `Select <title>`), `<id>` the entry's id in decimal. What a draft row holds is slice 23's.
- **Title**: the cell's first element holds the title alone, its text trimmed being the shown title, or `Untitled` where
  that is empty: in the list an `<a href>` to the entry's form, `<admin>/<handle>/<id>`, with `?locale=<code>` where the
  chosen locale is not the default and no query otherwise; in the trash any element, no link. After it, where the row is
  **missing**, the text `Not in <CODE> yet`, `<CODE>` the chosen locale upper-cased (`Not in NL yet`). Where the entry is
  the site's front page, the text `Front page` (no fixture entry is one).
- **Status** (the list only): `Published`. (`Changed` and `Draft`: slice 23.)
- **Author**: the name of the entry's owner, as text; with no owner, or an owner no account has any more, no account's
  name (PHP: an em dash). Searching for that placeholder is unspecified.
- **Last change** (`Trashed` in the trash): a `<time datetime="...">` whose `datetime` is an RFC 3339 instant equal to the
  entry's `updatedAt`, which the API answers (`content-model.md`), in any offset; its text is each app's own (PHP
  `3 Jan 2026`). In the trash it is when the entry was trashed: a move to the trash sets `updatedAt` (`ContentStore.php:312`).
- **Actions**: the row's menu, a `<details data-dropdown>` (`packages/ui/src/js/dropdown.ts`) whose `<summary>` has an
  accessible name naming the row (PHP: `Actions for <title>`), holding only what the account is offered:
  - in the list: `<a href>` with the text `Edit`, to the title's address; `View`, an `<a target="_blank">` with `rel`
    holding `noreferrer`, to the entry's live page in the chosen locale, only where it has a path there (no fixture entry
    has one: the seed builds no paths); **Move to trash**: `<form method="post" action="<admin>/<handle>/<id>/trash">`
    with the form token and a submit button with the text `Move to trash`.
  - in the trash: **Restore**: `<form method="post" action="<admin>/<handle>/<id>/restore">` with the form token and a
    submit button with the text `Restore`; **Delete for good**: a control with the text `Delete for good` and
    `data-dialog-open="<dialog id>"`, naming the `id` of a `<dialog>` (or of an element inside it) that holds
    `<form method="post" action="<admin>/<handle>/<id>/destroy">` with the form token and a submit button with the text
    `Delete for good`, and a control marked `data-dialog-close`. The dialog is in no `<form>` and no `<table>`, since a
    form inside another is dropped by the parser (`packages/ui/src/js/dialog.ts` opens it with `showModal()`). It asks
    first: the menu item only opens it.

## The selection

The list's one bulk action, Move to trash, over rows ticked on any of its pages (PHP: `packages/ui/src/js/entry-list.ts`,
which keeps the selection in `sessionStorage` under the handle). Inside `[data-entry-list="<handle>"]`, on a list with
rows (the trash has none of this):

- `<script type="application/json" data-entry-matched>`: a JSON array of the `value` of every row the search and filter
  left, on every page, in the list's order, as strings: what the bar counts and posts.
- in the selection column's header, `<input type="checkbox" data-select-page>` with an accessible name, `disabled` where
  the page has no row;
- `[data-selection-live]` with `aria-live`; `[data-selection-bar]`, `hidden`, holding `[data-selection-count]` (its text a
  count, `0` as drawn), `<form method="post" action="<admin>/<handle>/trash" data-selection-form>` with the form token and
  a submit button with the text `Move to trash`, and a `<button type="button" data-selection-clear>`.

The selection is offered on every list with rows, to every account that may open it, what it may trash or not (PHP; a
refused row is reported, "Moving a selection").

## The trash

`GET <admin>/<handle>/trash`: the entries of the type in the trash, rows built as the list's in every locale (shown in the
chosen locale, or marked missing), searched, sorted and paged by the same parameters and rules (`status` is unspecified
here: PHP gives every row the status `Trashed` and filters by it). The frame, the type's navigation item current;
`<title>` the plural followed by ` trash · Mainstay` (`Articles trash · Mainstay`); breadcrumb the plural, an `<a href>` to
the list carrying `locale` where it is not the default, then `Trash`, current. It holds the language links and, with rows,
the search form and the table (`aria-label` the plural followed by ` trash`), columns `Title`, `Author`, `Trashed`, then the
actions column, with sort links as the list's (`Trashed` sorting by `modified`), no selection column, no status filter,
the pager, all inside `[data-entry-list="<handle>"]`. No Trash or New link.

**Empty** (nothing of the type in the trash): no table, no search; a message (wording each app's own: PHP
`The trash is empty`).

## Moving one entry

`POST <admin>/<handle>/<id>/trash`, from a row's menu. Where the entry is outside the trash and the account may move it
there: it is in the trash, exactly as the API's `DELETE` leaves it (`content-model.md`, "Delete": gone from every read,
list, count and path of the API, its paths freed; `ContentStore::delete`), it leaves the list and joins the trash.
Refused, nothing changes: an entry the account may not move, an id no entry of the type has, one in the trash already, and
the site's front page (`Paths::guardTrashing`). Either way the answer is a `302` to the list, `<admin>/<handle>`, its query
string each app's own, and the page that follows shows a status where it moved and an error where it was refused
("Messages").

## Moving a selection

`POST <admin>/<handle>/trash` with `rows[]`, repeated, each an entry id in decimal digits, as the selection form posts it.
Each id given is moved as "Moving one entry" says, one after another; a value that is not decimal digits is ignored, an id
given twice is one, and a row refused (not allowed, not there, in the trash already, the front page) is left as it is
**without stopping the rest** (PHP fixed, "PHP behaviour not copied", 3). No `rows[]`, or none left, moves nothing. The
answer is a `302` to the list (PHP: `back()`, the page the form was on, its query kept), and the page that follows shows a
status (PHP: `Moved <n> entries to the trash.`) and, where any row was refused, at least one error. Each move stands on
its own: a request that fails part way leaves the rows moved before it moved.

## Restoring

`POST <admin>/<handle>/<id>/restore`, from a row of the trash. Where the entry is in the trash and the account may restore
it: it is back out of the trash, live in every locale it has, with its paths back where they are free and suffixed where
another took them meanwhile, its `updatedAt` the moment of the restore (`ContentStore::restore`); it leaves the trash and
is in the list again. Refused, nothing changes: not allowed, no entry of that id, one not in the trash. The answer is a
`302` to the trash, `<admin>/<handle>/trash` (PHP: `back()` where it restored, the page the form was on), and the page
that follows shows a status (PHP names the paths a restore took: `Restored at /blog/hello-2.`) or an error.

## Deleting for good

`POST <admin>/<handle>/<id>/destroy`, from the dialog of a row of the trash. Where the entry is in the trash and the
account may delete it: it is gone for good, every locale of it, its draft, its history and its place in every taxonomy;
for a term, its place in every entry's terms field (`ContentStore::destroy`). It is in no screen and no API read again, and
a restore of it is refused as one of an id no entry has. Refused, nothing changes: not allowed, no entry of that id, one
not in the trash (a live entry is never deleted for good from here). The answer is a `302` to the trash, and the page that
follows shows a status or an error.

## Messages

As `admin-frame.md`, "Messages": a status as an element with `role="status"`, an error as one with `role="alert"`, on the
page that follows the `302`, once. Their wording is each app's own. An error never names a class or anything of the code
(PHP fixed, "PHP behaviour not copied", 2).

## How the lists are tested

`contract/suite-admin` (`lists.test.ts`, `trash.test.ts`, helpers in `lists.ts`) signs in as the fixture's list accounts
("The fixture lists"), parses each page with jsdom and checks the hooks and data above against `fixtures/seed.json`: the
rows it expects are computed from the seed by this file's rules (shown title, missing mark, `updatedAt`, tie order), and
text order is checked on the titles made of ASCII alone (**D2**). Then it **mounts the served script** on a list (as
`frame.test.ts` does): no error; ticking a row shows the bar with a count of 1; ticking the page's box ticks every row;
Clear selection empties it; submitting the selection form adds one `rows[]` per selected row, which the suite then posts
as the browser would, and the rows are in the trash. On a trash page it clicks a row's `Delete for good` and the dialog it
names opens. The posts it makes are the forms the pages draw, with their tokens. What a row action reaches in the API is
not checked here (the admin suite has no API address); the API's own suite covers the trash.

## The fixture lists

Seeded entries have no owner, so every one is someone else's to every account; a case that needs an account's own entry
waits for the forms that create entries (slice 20). `fixtures/identity.json`'s list accounts:

| Account | Role, grants, denials | For |
| --- | --- | --- |
| `lists-admin` | `administrator` | reading every list: rows, order, search, filter, paging, language, empty screens |
| `lists-article` | `article_editor` (`edit_articles`) | Articles opens with Edit and no Move to trash; every other type is the not-found |
| `lists-viewer` | `viewer` (nothing) | every list and trash, and every `POST` here, is the not-found |
| `lists-trasher` | `viewer`, grants `edit_stories`, `delete_stories`, `delete_others_stories` | Stories: Move to trash and Delete for good, no Restore (no `publish`) |
| `lists-own` | `viewer`, grants `edit_stories`, `delete_stories`, `publish_stories` | Stories: no action on someone else's entry, and a posted one refused |
| `lists-denied` | `administrator`, denials `publish_entries`, `delete_others_people` | Stories with no Restore, People with no Move to trash: a denial beats `*` |
| `lists-terms` | `viewer`, grants `manage_tags` | Tags: every action; Topics is the not-found |
| `trash-editor` | `editor` | moving, restoring and deleting for good, one and by selection |

The suite writes: it moves to the trash, restores and deletes for good entries of `story`, `person`, `dossier` and `tag`,
which nothing else in `suite-admin` reads, and reads `article`, `blog_post`, `memo`, `album`, `note`, `topic` and `guide`
as seeded. Reseed before each run.

## Unspecified

- Markup, classes and wording beyond what this file names; the date's text; the placeholder of a missing author.
- Text order beyond **D2**; the NFC question of search; how `—` or an empty title sorts.
- `status` on the trash and on a taxonomy's list; a `status` other than the four; repeated or bracketed parameters;
  `page` not in plain digits; an id with leading zeros.
- The `locale` of the list a move to the trash lands on (PHP: the row's form names none, so the default's).
- `HEAD` and `OPTIONS`; a handle differing only in letter case.
- Concurrent moves, restores and deletes of one entry beyond what the API's contract says for its writes: each is the
  layer's, and the loser of a race is refused as an entry not there.
- How fast a list answers for a type with many entries (**D3**): PHP reads the whole type in every locale into memory
  and shapes it there (`EntryController::list`, "ponytail" note), which holds to a few thousand entries.
- Drafts in the list and the `Changed` and `Draft` statuses (slice 23); the author's assignment (the entry form, slice 20);
  the front page set or unset (slice 20).

## PHP behaviour not copied

1. A type the account may not open answered Laravel's own `403` page, outside the frame, while a handle no type has
   answered the admin's not-found, so a `403` told an account which private handles exist. **Fixed in PHP**:
   `EntryController::type` throws the not-found; `AdminTest::a_writer_is_offered_their_type_and_refused_the_rest` holds
   it (alike to the byte, list, form, trash and both trash `POST`s).
2. A row action refused, or on an entry not there in the state it needs, answered Laravel's bare `403` or `404` page,
   outside the frame. **Fixed in PHP**: `trash`, `restore` and `destroy` redirect to the list or the trash with an
   error, naming the capability missing or saying the entry is not there, never the layer's message, which names
   classes; `AdminTest::a_row_action_refused_or_on_an_entry_not_there_comes_back_to_its_screen_saying_so` holds it.
3. A selection holding a row already in the trash, or gone, answered a bare `404` after moving the rows before it, and
   moved none after it. **Fixed in PHP**: `trashMany` reports it and goes on;
   `AdminTest::a_selection_moved_to_the_trash_keeps_going_past_a_row_not_there_and_reports_it` holds it.
4. An `<id>` past 64 bits in a row action's path answered `500`. **Fixed in PHP**: those routes take 1 to 18 digits, as an
   invitation's (`routes/admin.php`), so a longer one is the not-found; held by the test of 2.
5. The not-found under a type's address (`<admin>/article/1/trash` by `GET`, `<admin>/article/nothing`) marked the type's
   navigation item current, so it was not the same page as any other not-found (`admin-frame.md`). **Fixed in PHP**:
   `missing.blade.php` draws the frame with no item current (`components/admin.blade.php`, `shows-current`);
   `AdminTest::a_path_under_the_admin_no_screen_answers_is_its_own_not_found` holds it.
6. A `page` past what a 64-bit integer holds (`?page=99999999999999999999999`) showed the first page, the cast to an int
   overflowing. **Fixed in PHP**: `packages/ui`'s `EntryList::shape` clamps the page before it becomes an int;
   `EntryListTest::a_page_past_the_largest_int_is_the_last_one` holds it, and the suite tests it.
7. Without ext-intl, PHP sorts titles with `strcmp`, so `beta` follows `Gamma`; **D2** asks for case to be ignored. Not
   changed: the reference app has ext-intl, and ext-intl is not one of the package's requirements.
8. `back()`, which PHP's `trashMany`, `restore` and `destroy` answer with, follows a `Referer` header, and would follow one
   naming another site. Only the account's own browser can send that request (the form token), so it is no way in; Rust and
   Go answer the fixed screens above. Not changed.
