# The admin frame, slice 18

What every signed-in page of the admin is drawn in, and the three screens that are nothing but the frame: the
layout (document, top bar, navigation, breadcrumb), what the navigation offers which account, the command centre and
the user menu, the dashboard as a shell, the settings screen, the account page, the admin's not-found, how the shared
build of the admin's stylesheet and script is served, and the page's language and theme. `contract/suite-admin` checks
it over HTTP, parsing each page, and mounts the served script on it ("How the frame is tested").

Read off the PHP package: `resources/views/components/admin.blade.php`, `dashboard.blade.php`, `settings.blade.php`,
`components/settings-screen.blade.php`, `account.blade.php`, `missing.blade.php`, `components/notices.blade.php`,
`src/Navigation.php`, `Http/DashboardController.php`, `SettingsController.php`, `UserController.php` (`account`,
`saveAccount`), `Auth/Accounts.php` (`update`), `routes/admin.php`, and `packages/ui`'s `shell`, `top-bar`, `sidebar`,
`sidebar-item`, `command-center` and `user-menu` components, `src/Navigation.php` (`activeKey`) and the behaviour layer
`src/js` the build bundles. Citations are `file:line` in `packages/cms` unless they name another package. Identity
(signing in, sessions, the form token, `419`, guests sent to `<admin>/login`, body size) is `identity.md`'s and holds on
every route here.

## What parity means for a page

Owner-facing decision, taken in this slice (see the report of slice 18): **a page is compared by what it carries, not
by its markup.** Each app draws its pages in its own template engine. What every app's page holds, and the suite
checks, is:

1. the **hooks**: every element, attribute, id and relation this file names, which the shared script looks for
   (`packages/ui/src/js`, `packages/editor/src`, `packages/cms/resources/js/src/main.ts`) or which a person or a screen
   reader relies on (landmarks, labels, the current page);
2. the **data**: the labels, addresses, order and current item of the navigation, the commands, the account named,
   the breadcrumb and the title, the values of the forms;
3. that the **served script mounts on the page without an error** and works its hooks ("How the frame is tested").

An app may add markup anywhere, and wrap a hook in elements of its own where this file does not say it is a child of
another. It may not leave out, rename or move a hook. **Classes are not compared.** The stylesheet is built from PHP's
Blade sources (`packages/ui`, `packages/cms/resources/views`), so an app's page looks like PHP's only where its markup
uses the classes `mainstay.css` defines; copying the class lists of `packages/ui`'s components is how an app gets PHP's
look. Nothing checks it.

## Routes

| Route | For | Answer |
| --- | --- | --- |
| `GET <admin>` | every account signed in | the dashboard ("The dashboard") |
| `GET <admin>/settings` | an account holding `manage_settings` | the settings screen; anyone else the not-found |
| `POST <admin>/settings` | an account holding `manage_settings` | see "The settings screen"; anyone else the not-found |
| `GET <admin>/account` | every account signed in | the account page |
| `POST <admin>/account` | every account signed in | see "The account page" |
| any other path under `<admin>`, any method | every account signed in | a later slice's screen, or the not-found |

PHP: `routes/admin.php:36`, `64-68`, `111`. `<admin>/` answers as `<admin>`. The paths later slices give
screens (a type's handle and what is under it, `media`, `users`, `roles`, `account/tokens`, `dashboard`) are
unspecified here: until its slice an app may answer such a path with the not-found. To a guest every route here is
`identity.md`'s `302` to `<admin>/login`, and a `POST` without the form token its `419`, before anything else.

## Every signed-in page

Every page an account signed in is answered under `<admin>` (each screen, the not-found) is `text/html` and holds:

- **The document**: `<!DOCTYPE html>`; `<html lang="en">` ("Language and theme"); `<meta charset="utf-8">`;
  `<meta name="viewport" content="width=device-width, initial-scale=1">`; `<meta name="csrf-token" content="<token>">`,
  the session's form token (`identity.md`, "The form token"), which a plugin's script reads (`packages/chat/src/main.ts:35`);
  `<title>`: the screen's title followed by ` · Mainstay` (U+00B7 between spaces), or `Mainstay` alone where the screen
  has none (the dashboard). PHP: `components/admin.blade.php:14-23`.
- **The stylesheet**, `<link rel="stylesheet">` in the head, and **the script**, `<script type="module">` as the last
  script in the body, of the shared build ("The shared build"). No other stylesheet or script of the admin's own (a
  plugin's are a later slice's).
- **The top bar**, a `<header>` that is no descendant of `<main>`, holding "Visit website", the command centre and the
  user menu.
- **The navigation**, `<nav aria-label="Sections">`.
- **One `<main>`**, holding first the breadcrumb, `<nav aria-label="Breadcrumb">`, then the screen.

The `<body>` may carry `data-saved` and `data-dirty`; what they mean is the entry forms' slice's (the script reads the
first and writes the second). Plugin tools, Screen options (`[data-dialog-open="screen-options"]` and
`<dialog id="screen-options">`) and the dialogs a field draws are later slices'.

### Visit website

An `<a>` inside `<nav aria-label="Main">` in the top bar, `target="_blank"`, `rel` holding `noreferrer`, its text
holding `Visit website`, its `href` the site's home in the default locale: the root of the default locale's prefix (`/`
for the fixture's `en`), at the origin the request was answered at or at the configured origin (PHP:
`components/admin.blade.php:6`, `32`).

### The navigation

`<nav aria-label="Sections">` holds the **groups** in order, each a `<ul>` of **items**, each item an `<li>` holding one
`<a href>`. A group with a name has a heading element whose id the `<ul>`'s `aria-labelledby` names, and whose text is
the name; a group without one has no `aria-labelledby`. An item's **label** is the text of its `<a>`, white space
collapsed and trimmed, leaving out any descendant marked `aria-hidden="true"` (the icon, whose markup is each app's
own). An `href` may be absolute or relative; the suite resolves it against the page's address.

**What an account is offered** (PHP: `Navigation.php:43-89`, `writes()` `172-179`, `library()`, `manages()`,
`accounts()`), each judged on the account as `identity.md`, "Accounts and roles", says (rules 1 and 3 of "What each
caller reads", no token in between, a denial of either form beating everything), in this order of groups, a group with
no item left out:

| Group | Name | Items |
| --- | --- | --- |
| 1 | none | Dashboard, `<admin>`, for every account |
| 2 | `Content` | each entry type the account holds `edit` of (`edit_<plural>` or `edit_entries`) and each taxonomy it holds `manage` of (`manage_<plural>` or `manage_terms`), except the types edited as pages |
| 3 | none | Media, `<admin>/media`, for every account (`Policies/MediaPolicy.php:18-21`) |
| 4 | `Globals` | each global the account holds `edit` of (`edit_<handle>` or `edit_globals`) |
| 5... | each heading of the types edited as pages, in the order its first type was declared | each type edited as a page under that heading, by the rule of group 2 |
| next | none | Settings, `<admin>/settings`, for an account holding `manage_settings` |
| last | none | Users, `<admin>/users`, then Roles, `<admin>/roles`, for an account holding `manage_users` |

- A type's item is `<admin>/<handle>`, labelled, for an entry type or a taxonomy, by its plural in words: the plural
  with each `_` a space and each word's first letter upper case (`blog_posts` is `Blog Posts`, `people` is `People`);
  for a global by its label (`Banner`). PHP names it from its class (`Navigation.php:158-166`); the fixture's plurals
  and labels give the same.
- Inside a named group the items are in order of their labels, compared lowercased with accents taken off, entry types
  and taxonomies together; the unnamed groups keep the order above (`Navigation.php:97-102`).
- A **type edited as a page** (PHP: one implementing `Content\HoldsPage`) has a heading of its own and is listed under
  it and not under `Content` or `Globals`. How a type is declared one is each app's own. The fixture's only one is
  `showcase`, heading `Showcases`.
- PHP's `Plugins` group, before Settings, lists each plugin's screens; the reference app's plugins have none, and
  plugins are slice 30's.

**The current item**: exactly one `<a>` in the navigation carries `aria-current="page"` where one item's path is the
request's path or a prefix of it ending at a `/`, the longest such path winning; Dashboard's only on `<admin>` itself
(`packages/ui/src/Navigation.php`, `activeKey`). Query strings do not count. Where no item matches (the account page,
the not-found) no `<a>` in the navigation carries `aria-current`.

PHP's navigation has no item with children; the toggles the script drives for them (`[data-sidebar-toggle]` with
`aria-controls`, a panel carrying `data-open`) are a later slice's, when an item has children.

### The command centre

One element `[data-command-center]` in the top bar, holding (PHP: `packages/ui/resources/views/components/command-center.blade.php`;
the script, `packages/ui/src/js/command-center.ts`, assumes every one of these once it finds the first two):

- `<input data-command-field>` with `role="combobox"`, `aria-expanded="false"` and an accessible name
  (`aria-label`);
- `[data-command-shortcut]`, `[data-command-empty]` (with `hidden`);
- `<ul data-command-list role="listbox" hidden>` with an `id`;
- `<template data-command-option>` whose first element is `[role="option"]` holding `[data-command-label]` and
  `[data-command-group]`;
- `<script type="application/json" data-commands>` holding the **commands**, a JSON array of
  `{"id", "label", "group", "href"}`:
  1. `group` `Go to`: every item of the navigation, in its order, `id` and `href` the item's `href`, `label` its label;
  2. then `group` `Create`: each entry type and taxonomy of groups 2 and 5 of the navigation, in the order the types
     are declared (the seed's), `id` `new-<handle>`, `label` `New ` and the type's label in lower case (`New blog
     post`, `New person`), `href` `<admin>/<handle>/new`. Globals have none.

  The `id`s are unique. An `href` may be absolute or relative. PHP: `Navigation.php:130-152`.

### The user menu

A `<details data-dropdown>` in the top bar (`packages/ui/src/js/dropdown.ts`), whose `<summary>` holds the account's
`name`, HTML-escaped. Inside it: the account's `name` and `email`; `<a href="<admin>/account">` with the text
`Account settings`; `<a href="<admin>/account/tokens">` with the text `API tokens` (the tokens screen is slice 25's);
and `<form method="post" action="<admin>/logout" data-sign-out>` holding the form token and a submit button with the
text `Sign out` (`identity.md`, "Pages and forms"; the script drops the browser's copies of unsaved forms when it is
posted, `packages/ui/src/js/form-copy.ts:83`). PHP: `components/admin.blade.php:51-56`, `packages/ui`'s
`user-menu`.

### The breadcrumb and the title

`<nav aria-label="Breadcrumb">` holds the screen's trail, deepest last: each crumb but the last an `<a href>`, the last
an element with `aria-current="page"` and no `href`. A crumb's label is its text, trimmed. PHP:
`packages/ui/resources/views/components/shell.blade.php:34-46`.

| Screen | `<title>` | Breadcrumb |
| --- | --- | --- |
| dashboard | `Mainstay` | `Dashboard` |
| settings | `General · Mainstay` | `Settings` (`<admin>/settings`), `General` |
| account page | `Account settings · Mainstay` | `Account settings` |
| not-found | `Not found · Mainstay` | `Not found` |

## The dashboard

`GET <admin>`: the frame, Dashboard current, and a screen whose content is unspecified until slice 30 (dashboard
widgets and their Screen options; PHP draws its widgets and offers `POST <admin>/dashboard`, `DashboardController.php`).

## The settings screen

For an account holding `manage_settings` (`Navigation::manages()`, `Policies/SettingsPolicy.php:16-19`); to anyone else
`GET` and `POST <admin>/settings` are the not-found, alike to the byte with it.

- `GET <admin>/settings`: the frame, Settings current; in the screen `<nav aria-label="Settings">` listing the settings
  screens, here `General` alone, `<a href="<admin>/settings" aria-current="page">`; and
  `<form method="post" action="<admin>/settings" data-dirty-form>` with an `id` and the form token. Every setting is a
  plugin's (`Navigation::settings()`), and the fixture's apps have no plugin with settings, so the form holds no other
  field and the screen has no Save button. Plugins' settings and their own screens are slice 30's.
- `POST <admin>/settings` with the form token: nothing is written (no plugin has a setting; a field posted for one is
  ignored), `302` to `<admin>/settings`, and the page that follows shows a status ("Messages").

## The account page

The account signed in changes its own `name`, `email` and password (`UserController.php:95-124`,
`Auth/Accounts.php:51-79`). Its role is shown, not changed: that is the accounts screens' (slice 24).

**`GET <admin>/account`**: the frame, no item current, and in the screen one
`<form method="post" action="<admin>/account" data-dirty-form>` with an `id`, the form token, and these inputs, each
with a `<label for>` naming its `id`:

| Input | Holds |
| --- | --- |
| `name`, `required`, `maxlength="255"` | the account's name, HTML-escaped |
| `email`, `type="email"`, `required`, `maxlength="255"` | the account's email |
| `password`, `type="password"` | nothing |
| `password_confirmation`, `type="password"` | nothing |
| `current_password`, `type="password"` | nothing |

and a submit button inside the form or naming it with `form="<id>"`. The page shows the name of the account's role
(PHP capitalises its first letter: `Editor`); how it is cased is each app's own.

**`POST <admin>/account`** with the form token and the fields above. The answer is always `302` to `<admin>/account`.
It is one change or none: refused for any reason, nothing of it is kept.

- **`name`** is trimmed as `identity.md` trims an email (Laravel's `TrimStrings`), required (missing or blank is
  refused), at most 255 characters.
- **`email`** is trimmed alike and lowercased (its ASCII letters at least; an address holding others is unspecified, as in `identity.md`, "An address"),
  required, an address as `identity.md` says, at most 255 characters, and no other account's: one another account holds,
  in any letter case, is refused.
- **`password`** empty or missing leaves the password as it is, whatever `password_confirmation` holds; blank
  (`identity.md`, "Blank") leaves it as it is too where `password_confirmation` is the same (PHP refuses a blank one
  whose confirmation differs; that case is unspecified). Otherwise it is a password chosen (`identity.md`, "Passwords",
  "Rules": at least 8 code points, `password_confirmation` equal) and taken exactly as sent.
- **`current_password`** is needed, checked exactly as a sign-in checks a password, where a new password is chosen or
  the email changes (differs from the stored one once trimmed and lowercased); without it, or wrong, the change is
  refused. A name alone needs none. PHP: `Accounts.php:59-65`.
- **The current password is throttled** as `identity.md`'s sign-in is ("Sign-in", "Throttling"), counted per pair of
  the account (its id: what the form's `email` holds, in any case or spacing, does not split the count) and the
  client's address, by the same address rule (a client's own `X-Forwarded-For` counts for nothing unless the app's
  trusted-proxy configuration says so). A try that needs the current password and is refused for it (missing or wrong)
  counts as a failure. After 5 failures within the minute that began with the first, every further try that needs the
  current password is refused without it being looked at, the right one included, until that minute is up, with **the
  answer a wrong one gets**: the same `302` and the same page that follows, so the lock tells nothing a wrong password
  does not. A locked try is refused whole, as any refusal is. A change saved that needed the current password clears
  the count; a change that needs none (a name alone) is neither locked nor clears it. Another account, or this one from
  another address, is not affected. PHP: `UserController::checkedThrottled`.
- **Saved**: the page that follows shows a status ("Messages") and the new values. A new password is `identity.md`'s
  "A password changed": every other session of the account ends and every other remember cookie stops signing in,
  while this browser stays signed in (with its remember cookie, if it had one); the account signs in with the new
  password and not the old. A new email: the account signs in with it and not the old one, its sessions go on, and
  **any reset or invitation link mailed before stops working** (links are kept under the address they were mailed to;
  PHP fixed, "PHP behaviour not copied", 2).
- **Refused**: the page that follows shows at least one error ("Messages"), and its `name` and `email` inputs hold what
  was sent, trimmed; the password inputs hold nothing. Which message is shown, and its wording, are each app's own.

## Messages

What a form's answer leaves for the page that follows it, shown once: a status as an element with `role="status"`, an
error as an element with `role="alert"` (PHP: `components/notices.blade.php`). Their wording is each app's own.

## The not-found

Any path under `<admin>` that answers no screen for the account signed in, with any method (and the form token where
the method needs one): `404`, the frame with no navigation item current, title and breadcrumb `Not found`, and a screen
that does not depend on the path (PHP: `routes/admin.php:111`, `missing.blade.php`). A screen the account may not open
answers the same not-found, **alike to the byte** with a path no screen has, once the form token is taken out: nothing
on it tells a screen that is there from one that is not. The fixture's not-found paths include `<admin>/no-such-screen`,
`<admin>/no/such/screen`, `<admin>/users/abc`, and `<admin>/settings`, `<admin>/users` and `<admin>/roles` for an account
holding neither `manage_settings` nor `manage_users`.

## The shared build

The admin's stylesheet, script and fonts are the files of **`packages/cms/dist`**, built by Vite from
`packages/cms/resources/js` (which bundles `packages/ui` and `packages/editor`) and committed. Every app serves them
**unchanged**, byte for byte: no app rebuilds, renames or rewrites them, and there is no manifest.

- The frame links `mainstay.css` and `mainstay.js` of the build at addresses of the app's own choice; the suite learns
  them only from the page. PHP: `<origin>/vendor/mainstay/mainstay.css?v=0.1.0`, `asset()` with
  `Mainstay::VERSION` (`components/admin.blade.php:20`, `79`), where a host publishes `dist` with
  `vendor:publish --tag=mainstay-assets` (`MainstayServiceProvider.php:165-167`) and its web server serves it.
- The whole folder is served under one address: the stylesheet names its fonts relative to itself
  (`url(./poppins-400-latin.woff2)`), so each file of `dist` is answered at the stylesheet's address with its own name
  in place of `mainstay.css`.
- `GET` of each answers `200` with the file's bytes, `Content-Type` `text/css` for `.css`, `text/javascript` for `.js`
  (a browser runs a module script only with a JavaScript type), `font/woff2` for `.woff2`, a `charset` parameter
  allowed on the text ones; to anyone, with or without a session, and with no `Set-Cookie`. The sign-in pages link the
  stylesheet as well (`auth.blade.php`).
- **Caching**: a browser must not keep a stale build once `dist` changes. Either the address changes with the bytes
  and the answer may be kept long (`immutable`), or the answer is revalidated (`Cache-Control: no-cache`, or a validator
  the browser checks). The reference app answers `no-cache` (`php/server.php`); see "PHP behaviour not copied", 3.
- **No build step** in the Rust and Go apps: they serve the `dist` of the commit they are built from, embedded at
  compile time or read from a folder they are configured with, which is each app's own.
- `packages/ui` serves nothing of its own: its theme and fonts reach the browser through `dist`, and its Blade
  components are PHP's templates, which the Rust and Go apps draw in their own engines.

## Language and theme

- **Language**: the admin's copy is English, in every app, and every admin page, the sign-in pages included, is
  `<html lang="en">` whatever the host's or the content's locale. The content locales (`?locale=` on lists and forms)
  are the entry screens' slice's. PHP fixed ("PHP behaviour not copied", 1).
- **Theme**: one, light, the stylesheet's. No app offers a choice of theme, stores one, or marks a page with one; a dark
  theme would be a change of the shared build, the same for all three apps.

## How the frame is tested

`contract/suite-admin` over HTTP, as `identity.md`'s tests: its browser (`browser.ts`) signs in as the fixture's accounts,
parses each page with **jsdom** (the repository's own development dependency, no script run while parsing), and checks
the hooks and data above. Then, on each frame page, it **mounts the served script**: it fetches `mainstay.js` from the
address the page names, runs it in jsdom against that page (`frame.test.ts`, with the layout calls jsdom lacks, such
as `scrollIntoView`, stubbed), and fails on any error it throws, then works the hooks: focusing the command field lists
one option per command with its label, and typing in the account form marks it `data-dirty`. No headless browser:
the script's behaviour is covered by its own tests (`packages/ui/src/js/*.test.ts`), and what this slice can get wrong is
markup the script does not find, which jsdom shows. A real browser comes with the first slice whose behaviour needs
layout or real navigation.

## The fixture navigation

`fixtures/identity.json`'s frame accounts and what the navigation offers each (Content's items in the order above):

| Account | Role, grants, denials | Groups after Dashboard |
| --- | --- | --- |
| `frame-admin` | `administrator` | Content (every entry type and taxonomy but `showcase`), Media, Globals (every global), Showcases, Settings, Users and Roles |
| `frame-editor` | `editor` | Content, Media, Globals and Showcases as `frame-admin`; no Settings, Users or Roles |
| `frame-article` | `article_editor` (`edit_articles`) | Content (`Articles`), Media |
| `frame-viewer` | `viewer` (nothing) | Media |
| `frame-settings` | `settings_manager` (`manage_settings`) | Media, Settings |
| `frame-users` | `account_manager` (`manage_users`) | Media, Users and Roles |
| `frame-granted` | `viewer`, grants `edit_memos` | Content (`Memos`), Media |
| `frame-denied` | `administrator`, denials `edit_blog_posts`, `manage_settings` | as `frame-admin` without `Blog Posts` and Settings |

`profile`, `mover` and `changer` change their name, email and password on the account page; `guessed` has its
current password locked, `neighbour` changes its email while `guessed` is locked, and `cleared` has its count cleared.

## Unspecified

- Markup, classes and wording beyond what this file names; icons; the initials and anything else in the user menu.
- The dashboard's screen (slice 30); `POST <admin>/dashboard`.
- Which message a refused account change shows when several things are wrong, and its wording; the status wording.
- `HEAD` and `OPTIONS`; a path differing only in letter case (PHP: the not-found); `<admin>//`.
- Whether the asset address carries a version marker and what it holds; other files of `dist` (`OFL.txt`).
- Concurrent changes of one account's page, and how many concurrent tries can pass the current-password lock before it
  holds (PHP reads the count and then adds to it, as at sign-in).
- How a try that is wrong in something besides the current password (an unconfirmed new password, a taken email, a blank
  name) bears on the count. PHP refuses an unconfirmed new password before it looks at the current password, so that
  try neither counts nor clears; it looks at the current password before the rest, so a wrong one beside a blank name
  counts, and a right one beside it neither counts nor clears.

## PHP behaviour not copied

1. The admin's `<html lang>` was the host's application locale (`app()->getLocale()`), so a host set to `nl` marked the
   admin's English copy as Dutch and a screen reader read it with a Dutch voice. **Fixed in PHP**:
   `components/admin.blade.php` and `auth.blade.php` say `lang="en"`;
   `AdminTest::every_admin_page_is_marked_english_whatever_the_hosts_locale` holds it.
2. A reset or invitation link is kept under the email it was mailed to (`mainstay_password_reset_tokens.email`), and
   changing an account's email left it there, so the next account given that address (a new account, or one moved to
   it) could be reset by whoever held the old link, and the account itself by its link once it changed its email back.
   **Fixed in PHP**: `Accounts::update` deletes the link of the address it leaves;
   `AccountTest::a_link_mailed_before_an_email_change_resets_nobody_after_it` holds it, and the suite tests it (a link
   mailed before an email change and back is refused).
3. PHP leaves serving and caching the build to the host's web server, busting with `?v=<Mainstay::VERSION>`, which does
   not change when `dist` is rebuilt between releases. Not changed in the package; the reference app, which has no web
   server in front of it, serves `dist` at `/vendor/mainstay/` itself with `Cache-Control: no-cache` (`php/server.php`).
4. The account page checked the current password without any throttle, so whoever held a signed-in session (a browser
   left open, a stolen cookie) could guess the account's password as fast as the server answered, and then change its
   email and password. **Fixed in PHP**: `UserController::checkedThrottled` throttles it as a sign-in is, through
   Laravel's `RateLimiter` and `LoginController::ATTEMPTS`;
   `AccountTest::five_wrong_current_passwords_lock_the_account_page_check_for_a_minute` and
   `AccountTest::a_right_current_password_clears_the_count_and_a_wrong_new_password_counts_too` hold it, and the suite
   tests it (`account.test.ts`, "the current password guessed on the account page").
