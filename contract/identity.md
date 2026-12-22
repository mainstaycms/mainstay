# Identity, slice 17

Who signs in to the admin and how: accounts and roles, signing in and out, the session and its cookies, the form
token (CSRF), forgotten passwords and invitations by mail, and how a password is kept. This is black-box HTTP
behaviour every app gives under its admin prefix; `contract/suite-admin` checks it over plain HTTP with a cookie
jar. The admin's screens themselves (the layout, lists and forms, the accounts and roles screens, the account page)
are later slices; this file fixes only what identity needs of them.

Read off the PHP package: `packages/cms/src/Auth`, `src/Http/LoginController.php`, `PasswordController.php`,
`UserController.php`, `StartSession.php`, `AuthenticateSession.php`, `PreventRequestForgery.php`, `routes/admin.php`
and the migrations; citations are `file:line` in `packages/cms`. What PHP does that is not copied is at the end.

## Where it lives

The admin has a prefix of its own, `<admin>` below: `admin` in PHP (`MAINSTAY_PATH`, `config/mainstay.php:22`), at
the root of the host or of `MAINSTAY_DOMAIN`. The prefix is each app's own choice; the suite learns it only from
`MAINSTAY_ADMIN_URL`.

| Route | For | Answer |
| --- | --- | --- |
| `GET <admin>/login` | anyone | the sign-in form; `302` to `<admin>` for an account signed in already |
| `POST <admin>/login` | anyone | see "Signing in" |
| `POST <admin>/logout` | anyone | `302` to `<admin>/login`, signed out; see "Signing out" |
| `GET <admin>/forgot-password` | anyone | the form asking for a link |
| `POST <admin>/forgot-password` | anyone | see "Asking for a link" |
| `GET <admin>/reset-password/<token>?email=<email>` | anyone | the form choosing a password, `200` whatever the token |
| `POST <admin>/reset-password` | anyone | see "Choosing a password" |
| `POST <admin>/users/<id>/invite` | an account that may manage accounts | see "Invitations" |
| `GET <admin>` | an account signed in | `200`, an HTML page naming the account; see "Pages and forms" |
| any other path under `<admin>`, any method | an account signed in | the admin's screens (later slices) |

PHP: `routes/admin.php:19-26`, `35`, `53`. To a guest, every path under `<admin>` but the guest routes above is a
`302` to `<admin>/login` (`Authenticate.php:22-28`): `<admin>`, `<admin>/`, `<admin>/account`, `<admin>/users/1`, a
path no screen has, any query string. That comes after the form token: a guest's `POST` without one is the `419` of
"The form token". `<admin>/logout` is for anyone: a guest signing out gets the same `302`.

A path that takes only a `POST` (`<admin>/logout`, `<admin>/reset-password`, `<admin>/users/<id>/invite`) is any other
path to a `GET`: a guest is sent to sign in, an account signed in is answered `404`. What any other method not listed
for a route is answered (PHP: the guest's `302` or `419` first; Rust and Go: `405`), `HEAD` and `OPTIONS` included, is
unspecified.

**Body size** (this section was silent): every app takes a body of up to 1 MiB, 1048576 bytes, on every route here, as the
API does. The Rust and Go apps refuse a longer one with `413`, before the form token is looked at; PHP takes what its
host's `post_max_size` allows (8 MiB by default, an empty body past it). A password is as long as the body that carries it,
which is why the limit is the longest a password can be.

## Accounts and roles

An **account** is stored with an id, a `name` (at most 255 characters), an `email` (at most 255, stored lowercased,
unique), a password hash or none, one **role**, its own `grants` and `denials` (lists of capability names), and its
stamps (`migrations/2026_10_07_000003_create_mainstay_users_table.php`). An account with no password is one invited
and not signed up yet: it signs in with nothing until it chooses a password from a mailed link.

A **role** is a `name` (at most 255 characters, stored lowercased and trimmed, unique) and a list of capability
names, `["*"]` holding every one (`migrations/2026_10_07_000002_create_mainstay_roles_table.php`,
`Auth/Accounts.php:124-147`). Two are built in: `administrator` (`*`) and `editor` (`edit_entries`,
`edit_published_entries`, `edit_others_entries`, `publish_entries`, `delete_entries`, `delete_others_entries`,
`edit_globals`, `publish_globals`, `manage_terms`, `upload_media`, `edit_others_media`); a site adds its own.

What an account holds is the API's "Access", "What each caller reads", rules 1 and 3, with no token in between: a
denial of either form beats everything, `*` counts only in the role, a grant adds names. A session is the whole
account; a token is the account limited by the token (`Auth/User.php:69-82`). The capability names are the ones
"Minting a token" derives (`edit_<plural>`, `edit_entries`, `manage_users` and the rest). Role, grants and denials are
read on every request, so a change applies to the next one. The admin offers what the same Gate allows over the API.

Any account with a password may sign in, whatever it holds, none included. What it may do once in is each screen's
(later slices), with one exception here: an invitation needs `manage_users` and covering the account invited
("Invitations").

**Exposed:** no API route answers anything of an account or a role. A signed-in page names its own account
("Pages and forms"); the accounts and roles screens are a later slice. A password hash, a remember token and a
reset token never leave the server.

**The first account** is made on the server, never over the web, so a new server has no page that whoever reaches it
first can claim. PHP: `mainstay:user <email> --role=<name> [--name=<name>]`, which asks for the password twice and
never takes it as an argument (`Console/UserCommand.php`). Each app has a command of its own for it; its form is the
app's own, since the suite never runs it (it asks interactively).

## The fixture accounts

`fixtures/identity.json`, loaded after `fixtures/seed.json` by the app's seed command: `roles` (`name`,
`capabilities`, as the seed's) and `users`, each with a fixed `id`, `email`, `name`, `role` by name (a role of either
file), optionally `grants` and `denials` (lists of capability names, as the seed's users; none where absent) and `password`, a plain fake test value, or `null` for an account invited and not signed up. The file holds no
hash: the seed command makes each account's hash from its plain password as "Passwords" says, with a salt of its own,
so the stored hashes differ from app to app and from run to run. Ids are stored as given. Like the seed's tokens,
these passwords are public in this repository: **never load the file into anything real.** PHP: `php/prepare.php`
creates them through the model, whose `password` setter hashes them (`Auth/User.php`). It is a file of its own so that seed commands that refuse unknown keys in
`seed.json` (Go's) keep working before they load it.

Each account serves one part of the suite, so that one test's sessions, throttle and links never meet another's:
`session` signs in and out, `remember` remembers, `throttled` is locked, `wrong` fails, `reset` and `resend` and `host`
ask for links, `manager` (administrator) and `limited` (`account_manager`, only `manage_users`) invite, `invitee`
(editor) and `invited-admin` (administrator) have no password, `spaced`'s password begins and ends with spaces, and
`long` chooses a password longer than 72 bytes. The `frame-*` accounts, `profile`, `mover`, `changer`, `guessed`,
`neighbour` and `cleared` are the admin frame's (`admin-frame.md`, "The fixture navigation"); the `lists-*` accounts and
`trash-editor` are the lists' (`admin-lists.md`, "The fixture lists").

## Pages and forms

Every page here is `text/html`. Forms are posted `application/x-www-form-urlencoded`; the suite sends
`Accept: text/html`, as a browser does. A form's answer is a redirect, never a page: `302` with a `Location`, absolute
or relative (the suite resolves it against the address asked). A refused form is redirected to its own form page,
which then shows what was wrong; what it shows and how is each app's own here (later slices fix the screens' copy),
except that two answers the contract calls alike are alike to the byte once the form token and the email typed are
taken out.

Every page that holds a form holds the form token as `<input type="hidden" name="_token" value="...">` (attributes in
any order). `GET <admin>`, signed in, answers `200` with a page that holds the account's `name` (HTML-escaped) and a
sign-out form posting to `<admin>/logout` with its token (PHP: the dashboard in the admin's shell,
`views/components/admin.blade.php:16`, `52`, which also carries `<meta name="csrf-token" content="...">`).

## Signing in

`POST <admin>/login` with `_token`, `email`, `password` and, to be remembered, `remember=1`
(`views/login.blade.php`).

- **Success**: `302` to the admin address the browser asked for as a guest (path and query) where there was one, else
  to `<admin>`; the session is a new one ("The session") and signed in (`LoginController.php:50-61`). An address
  outside the admin is never where a sign-in sends the browser: nor one holding a backslash or a line break, nor one longer
  than 2048 bytes, which is not kept at all (a sign-in then goes to `<admin>`; PHP keeps any length and one with `//`
  after the prefix, which stay inside the admin's host).
- **The email** is matched with its ends trimmed as Laravel's `TrimStrings` trims them: Unicode white space, U+200B,
  U+200E and U+FEFF, and NUL (which PHP's input drops), and in any letter case: it is lowercased, as stored, **in ASCII
  only**, so no letter of another script (U+0130, the Kelvin sign) becomes one an address holds. **The password** is
  taken exactly as sent, every byte, spaces at either end included.
- **An address** (this section was silent) is `local@domain` of at most 255 bytes, the last `@` splitting it: the local
  part at most 64 bytes in dot-separated, non-empty atoms of ASCII letters, digits and ``!#$%&'*+/=?^_`{|}~-``, the
  domain dot-separated labels of 1 to 63 ASCII letters, digits and hyphens, none beginning or ending with one. Every app
  accepts these. What PHP's validator also accepts (non-ASCII letters, an IP literal, a quoted local part, a local part
  past 64 bytes) and the Rust and Go apps refuse is unspecified, and no account the suite makes holds one.
- **Blank** (this section was silent): a password that is nothing but space, tab, line feed, carriage return, vertical
  tab and NUL, as PHP's `trim()` takes off and Laravel's `required` rule reads as none, is no password, here and where one is
  chosen. A sign-in with one is the "missing or blank" refusal below, never counted; a non-breaking space or any other
  character is a password.
- **Refused**: a wrong password, an email no account has and an account with no password are **one answer**, so the
  form tells nobody which accounts exist: `302` to `<admin>/login`, signed in as nothing, and the page that follows
  the same in all three (`LoginController.php:45-49`). A missing or blank `email` or `password`, or an `email` that is
  no address, is refused the same way, with a message of its own (it says nothing of any account) and no failure
  counted.
- **Throttling**: failures are counted per pair of the email (trimmed, lowercased) and the client's address. The
  sixth try within the minute that began with the first counted failure is refused without the password being
  looked at, the right one included: the same `302`, with a message saying so, until that minute is up. A success
  clears the count. Another email from the same address is not affected. An email no account has is counted and
  locked alike (`LoginController.php:21`, `36-49`; Laravel's `RateLimiter`, one minute). Behind a proxy the client's
  address is the app's trusted-proxy configuration's.
- **Timing** is unspecified. PHP answers a sign-in in no less than 200 ms whatever the outcome (Laravel's `Timebox` in
  `SessionGuard`), so an unknown email is not answered faster; an app should not let one be.
- `GET <admin>/login` while signed in is a `302` to `<admin>`.

## The session

One cookie, **`mainstay_session`**, carries it (`Http/StartSession.php:26`), apart from any session of the host's
site. Attributes: `HttpOnly`, `SameSite=Lax`, `Path=/`, and a lifetime of **120 minutes**, given as `Max-Age=7200`
or an `Expires` 120 minutes ahead, which every answer under `<admin>` renews, so a session ends after 120 minutes
without a request (the host's `session.lifetime`, Laravel's default). `Secure` where the app is served over HTTPS
(PHP: `SESSION_SECURE_COOKIE`); the suite runs over plain HTTP and does not look at it. The value is opaque and
the session is kept on the server: a cookie value the app issued earlier is worth only what its session is worth
now.

- A session is **new on signing in**: the session a guest held is ended, so the cookie the browser held before
  signs nobody in (no session fixation). The form token changes with it ("The form token").
- No absolute lifetime is fixed (PHP has none).
- An admin answer sets no cookie but `mainstay_session`, and, on a sign-in that asks for it, the remember cookie.
  No `XSRF-TOKEN` cookie (`Http/PreventRequestForgery.php:13-16`).
- Every session of an account ends when its password changes ("A password changed").

## Remember me

A sign-in with `remember=1` also sets a second cookie (name the app's own, not `mainstay_session`): `HttpOnly`,
`SameSite=Lax`, `Path=/`, lifetime **400 days** (Laravel's default). With the session gone, that cookie signs the
browser in again as the account and a new session starts. Without `remember=1` no second cookie is set, and with the
session cookie gone the browser is a guest. The remember cookie stops signing in once the account signs out with it
("Signing out") or its password changes. Whether signing out on one device also forgets the remember cookies of
the account's other devices is unspecified (PHP forgets them all: one remember token per account).

## Signing out

`POST <admin>/logout` with `_token`: the session is ended on the server and a new, empty one started with a new
form token; the remember cookie it held signs nobody in; `302` to `<admin>/login` (`LoginController.php:64-71`). The
cookie the browser held before signing out signs nobody in again. Signing out is a `POST` only.

## The form token

Every `POST` under `<admin>` (and every other method but `GET`, `HEAD` and `OPTIONS`) needs the form token of its
session, or the browser's word that the request is its own page's (`Illuminate\...\PreventRequestForgery::handle`):

- the token is per session, read from the page (`_token` input, see "Pages and forms") and sent as the `_token`
  field or the `X-CSRF-TOKEN` header, and compared in constant time;
- a request carrying `Sec-Fetch-Site: same-origin` passes without it (a browser sets that header and no page's script
  can); `same-site`, `cross-site` and `none` need the token;
- anything else is **`419`** and nothing is done: not signed in, no failure counted, no mail, nothing written. The
  `419` body is unspecified (PHP: its "Page Expired" page, or `{"message":"CSRF token mismatch."}` to a client asking
  for JSON).

The token changes when the account signs in and when it signs out: the earlier one is then a `419`. Another
session's token is a `419`.

## Passwords

- **Rules** for a password chosen (reset, invitation, the account page, the first-account command): at least 8
  characters (code points), and confirmed: `password_confirmation` equal to `password`. PHP: `Password::defaults()`,
  min 8 unless the host sets other defaults. No upper bound of the contract's (owner decision 1): a password is as
  long as the body that carries it.
- **Hashing**: **Argon2id** (RFC 9106) in every app, whatever hasher its framework defaults to, with the same
  parameters, so a hash one app writes checks in the others (owner decision 1):

  | Parameter | Value |
  | --- | --- |
  | memory | 47104 KiB (46 MiB) |
  | iterations (time cost) | 1 |
  | lanes (parallelism) | 1 |
  | version | `0x13` (19) |
  | salt | 16 bytes, fresh from a cryptographically secure source for every hash |
  | hash (tag) length | 32 bytes |
  | input | the password's bytes exactly as sent (UTF-8, not normalized, nothing trimmed); no secret key, no associated data |

  These are OWASP's first Argon2id choice; a check takes about 40 ms in PHP on the development machine. **Stored**
  as the PHC string PHP's `password_hash()` writes, in the account's password column:
  `$argon2id$v=19$m=47104,t=1,p=1$<salt>$<hash>`, `<salt>` and `<hash>` in standard base64 (`A-Za-z0-9+/`) without
  padding, 22 and 43 characters: 97 characters in all. **Checked** by the parameters, salt and hash the stored string
  names, the hash compared in constant time; a stored value that is not an `$argon2id$v=19$` string, or is one outside the
  **bounds** below, signs nobody in (and costs as much as a check, so a sign-in does not tell).
  A sign-in may rewrite a hash of other parameters at these (PHP does, Laravel's rehash on sign-in); none is ever
  written with other parameters. PHP: `Auth/PasswordHasher.php` (Laravel's `Argon2IdHasher` with these as constants),
  the `password` setter of `Auth/User.php`, and the `mainstay` user provider (`MainstayServiceProvider.php`), which
  checks with it; the host's `hashing` config is not read. Rust: the `argon2` crate. Go: `golang.org/x/crypto/argon2`
  (`IDKey`), already in the module graph, which leaves the PHC string to the app.
- **Bounds on a stored hash** (this section was silent): the string names its own costs, so one someone wrote could ask for
  all the memory there is. A check is made only of a string of exactly the form above, read strictly: `m=`, `t=` and `p=` in
  that order, each decimal digits with no sign, no leading zero and at most 10 of them; `<salt>` and `<hash>` standard
  base64 without padding, with no stray bits in the last symbol; and within **8 x p <= m <= 131072** KiB (128 MiB),
  **1 <= t <= 8**, **1 <= p <= 16**, a salt of 8 to 64 bytes and a hash of 16 to 64 bytes. Anything else is no password. The
  Rust and Go apps hold to this. PHP's `password_verify()` has no such bounds and reads what it is given (a hash outside
  them is only ever one someone wrote into the database).
- **No bcrypt hash is accepted**, nor any other kind: no app has had a release, so no account holds one, and there
  is no compatibility path. An account left with one (a database from before this decision) signs in with nothing
  until it chooses a password by a mailed link.
- **Every byte counts** where a password is checked: two passwords that differ anywhere are different passwords.
  `suite-admin` chooses 72 `x` followed by `A` and is refused with 72 `x` followed by `B`, and with 72 `x` alone.

## A password changed

When an account's password changes, by a mailed link (reset or invitation) or on the account page (a later slice),
every session of that account but the one that changed it ends: its next request is a guest's. Every remember cookie
of the account stops signing in. API tokens are not touched: they are credentials of their own ("Access", "Secrets
and storage"). PHP: the password hash is kept in the session at sign-in and compared on every admin request
(`LoginController.php:55-59`, `Http/AuthenticateSession.php`), and a new remember token is written with the password
(`PasswordController.php:51-54`, `Auth/Accounts.php:72-74`, `UserController.php:100-122`). A reset does not sign the
browser in.

## Asking for a link

`POST <admin>/forgot-password` with `_token` and `email` (`PasswordController.php:27-34`).

- **One answer** whether or not the email has an account, whether the account has a password or not, and whether a
  link was mailed a moment ago: `302` to `<admin>/forgot-password`, and the page that follows the same.
- An account the email names (trimmed, any case), invited accounts included, is mailed **a reset link**, unless it
  was mailed one in the last **60 seconds**, in which case nothing is sent and the earlier link stays good
  (`MainstayServiceProvider.php:68`, `throttle` 60).
- A new link **replaces** the account's earlier one, which stops working: an account has at most one good link
  (reset and invitation alike).
- A missing or invalid `email` is refused with a message of its own, nothing mailed.

## The link and its token

A link is `<admin>/reset-password/<token>?email=<email>`, `<email>` URL-encoded, at the app's **configured origin**:
the scheme, host and port the app is configured to be served at (PHP: `app.url`, or `MAINSTAY_DOMAIN` where the admin
has one; `APP_URL` in the reference app and in the Rust and Go apps). Never the request's `Host` header, which is
whatever the sender wrote: a link built from it hands the token to any host an attacker names. An app may instead
refuse a request for a host it does not serve, with a `4xx`, and then mail nothing (`Auth/MailedUrl.php`).

- The **token** is URL-safe (`[A-Za-z0-9_-]`) and holds at least 128 bits from a cryptographically secure source.
  PHP: 64 lowercase hex characters, an HMAC-SHA256 of 40 random characters under the app key (Laravel's
  `DatabaseTokenRepository::createNewToken`).
- **Stored** as `hex(sha384(token))`, 96 lowercase hex characters, as API tokens are ("Access", "Secrets and
  storage"), with the account it is for and when it was made; never the token itself. It is checked by hashing what
  was sent and comparing in constant time. PHP: `mainstay_password_reset_tokens` (email, token, created_at), one row
  per account, through `Auth/ResetLinks.php`.
- **Expiry**: 60 minutes after it was made (`expire` 60). **Single use**: a password chosen with it deletes it.
  Deleting the account deletes it (`Auth/Accounts.php:103-112`).

## Choosing a password

`GET` of a link answers the form (`200`, its token, whatever the link's token: the `POST` decides). `POST
<admin>/reset-password` with `_token`, `token`, `email`, `password` and `password_confirmation`
(`PasswordController.php:41-61`).

- **Success**: the account's password is the new one, the link is used up, every session and remember cookie of the
  account ends ("A password changed"), and the answer is `302` to `<admin>/login`, signed in as nothing. The email is
  matched trimmed and in any case.
- **Refused, the link still good**: a missing `token` or `email`, a password the rules refuse (blank ones included), a
  confirmation that differs. `302` to the form, nothing changed. **The form** (this was silent) is
  `<admin>/reset-password/<token>?email=<email>` built from what was sent: the `token` as sent (percent-encoded) and the
  `email` as sent with its ends trimmed as for a sign-in, not lowercased; where no `token` was sent, `<admin>/forgot-password`.
  PHP goes "back" to the page the request came from ("PHP behaviour not copied", 4), which is the form of the link when it was
  opened first.
- **Refused alike**: a token that is not the account's good link (unknown, mistyped, expired, used, another
  account's) and an email no account has are one answer: `302` to that same form, nothing changed, the same message.
  A good link stays good after a refusal naming it with another email.

## Invitations

`POST <admin>/users/<id>/invite` with `_token`, from an account signed in (`UserController.php:80-85`, `124-136`,
`Auth/Accounts.php:85-98`, `Policies/AccountPolicy.php:42-45`).

- **Mailed** to account `<id>` when it has no password and the account signed in holds `manage_users` and covers every
  name the invited account's role and grants hold, as "Minting a token", "What an account can hand out" says (`*`
  only through a role of `*` and no denial): **an invitation**, holding a link of the same kind as a reset's, which
  replaces any earlier link of the account. Not throttled: every invitation mails a new link. Answer: `302` to
  `<admin>/users/<id>`.
- The invited account chooses its first password through the link as "Choosing a password" says, and then signs in.
- **Refused, nothing mailed**: a guest, `302` to `<admin>/login`; an account without `manage_users`, `404` (the
  accounts' screens are the admin's not-found to it); one that does not cover the invited account, `403`; an account
  that has a password already, `302` with a message (a forgotten password is reset from the sign-in page) to
  `<admin>` and not to `<admin>/users/<id>`, where only a mailed invitation goes (`suite-admin` checks the difference; PHP
  goes "back", "PHP behaviour not copied", 4); an id no account has, `404`. An id is digits and nothing else (`+1`, `1e3`, a space, `abc`: `404`),
  and one no account can have (18 digits at most) is a `404` too; PHP answers the last only on this route.

Making an account and mailing its first invitation in one step (`POST <admin>/users`) belongs to the accounts screens,
a later slice; the mail and link are this section's.

## Mail

Each app sends its mail over **SMTP** to a host and port it is configured with, as it would in production. The
suite's sink (`suite-admin/mail.ts`) is an SMTP server on `127.0.0.1` at `MAINSTAY_SMTP_PORT`, offering no TLS and
no AUTH; the app under test is configured to send there. A mail reaches the SMTP server within **5 seconds** of the
answer that caused it; whether before or after that answer is the app's own.

What the suite reads of a mail: its envelope recipient (the account's email), its `Subject`, and its `text/plain`
part (alone, or in a `multipart/alternative`; quoted-printable, base64 or plain).

| Mail | `Subject` | The text holds |
| --- | --- | --- |
| reset link | `Reset your Mainstay password` | the link, and `60 minutes` |
| invitation | `Your Mainstay account` | the link, the inviting account's `name`, and `60 minutes` |

Every web address in a mail is at the configured origin. `From`, an HTML part and the rest of the wording are each
app's own (PHP: `Auth/ResetPassword.php`, `Auth/Invitation.php`, through Laravel's mail notification layout, which
adds the host's `app.name`). A mail that cannot be sent is not the suite's business (PHP answers a reset `500`, an
invitation `302` with a message).

## Concurrency

Two sign-ins of one account each get a session of their own; signing out of one leaves the other. Two links asked
for at once leave the account with at most one good link. Beyond that unspecified.

## Decided: owner decision 1

bcrypt, which all three frameworks ship, ignores every byte of a password past the 72nd, and the contract asks that
every byte count. The owner chose **Argon2id in every app** over bcrypt with a 72-byte bound: no bound beyond the
body's, the parameters and stored form of "Passwords". PHP hashes Mainstay's accounts with Argon2id whatever the
host's default (PHP 8.4 has it built in), Go uses `golang.org/x/crypto/argon2` (already in its module graph), Rust
takes the `argon2` crate, a new dependency. Accounts holding bcrypt hashes get no compatibility path, since nothing
has been released.

## Unspecified

- Markup and wording beyond what "Pages and forms" names, until the screens' slices; the `419` body.
- An answer to a client asking for JSON (PHP: `422` with `errors` for a refused form, `401` for a guest, `419` JSON).
- `remember` values other than `1` and absent (PHP takes `true`, `on`, `yes`); a `Location` being absolute or
  relative; `HEAD` and `OPTIONS`.
- The remember cookie's name and every cookie's value; `Secure` over plain HTTP.
- Where a refused form sends a browser that sent a `Referer`, or that never fetched the form ("PHP behaviour not
  copied", 4); the suite sends no `Referer` and always fetches the form first.
- Whether a sign-out forgets the account's other devices' remember cookies ("Remember me").
- Timing; how long a throttle message says to wait; mail sent before or after its answer.

## PHP behaviour not copied

1. A mailed link took its scheme, host and port from the request: `route('mainstay.password.reset', ...)` in
   `ResetPassword` and `Invitation` built it from the `Host` header when the admin had no `MAINSTAY_DOMAIN`, so a
   `POST <admin>/forgot-password` sent with `Host: attacker.example` mailed the account a link to `attacker.example`
   carrying a good token (password-reset poisoning). Found by the suite. **Fixed in PHP**: both mails build their
   addresses through `Auth/MailedUrl.php` from `app.url` (or the admin's domain, which routing already holds requests
   to); `IdentityTest::a_mailed_link_points_at_the_configured_origin_whatever_host_was_asked_and_its_token_is_kept_as_a_sha384_digest`
   and `::an_invitation_points_at_the_configured_origin_whatever_host_was_asked` hold it, and the suite tests it. A
   host that never set `APP_URL` now mails `http://localhost` links: Laravel's own advice is to set it.
2. Reset and invitation tokens were stored hashed with the host's password hasher (bcrypt), Laravel's
   `DatabaseTokenRepository` default; the contract keeps them as API tokens are. **Fixed in PHP**:
   `Auth/ResetLinks.php` builds the `mainstay` broker from `auth.passwords.mainstay` with a SHA-384 digest in place of
   the hasher; `PasswordController`, `Accounts::invite` and `AccountTest` use it. Links mailed before the change stop
   working (they expire in an hour anyway). A host's `auth.passwords.mainstay` `driver: cache` is no longer honoured.
3. bcrypt reads only the first 72 bytes of a password and PHP neither refuses longer ones nor sets Laravel's
   `hashing.bcrypt.limit`: an account whose password is 72 `x` followed by anything signs in with 72 `x` followed by
   anything else (reproduced over HTTP against the reference app). **Fixed in PHP** by owner decision 1: Mainstay's
   accounts are hashed and checked with Argon2id at the contract's parameters whatever the host's hasher
   (`Auth/PasswordHasher.php`), a bcrypt hash signs nobody in, and the account page no longer calls Laravel's
   `logoutOtherDevices()`, which checks with the host's hasher. `IdentityTest::a_password_is_kept_as_argon2id_whatever_the_hosts_hasher_and_every_byte_counts`,
   `::a_bcrypt_hash_from_before_signs_nobody_in` and
   `::an_argon2id_hash_of_other_parameters_signs_in_once_and_is_kept_at_these_from_then_on` hold it, and the suite
   tests it.
4. A refused form redirects "back" (Laravel's `back()`): to the request's `Referer` when there is one, any host's,
   and to the site root when the session never fetched a page. The contract sends it to its form page ("Choosing a
   password", "Invitations"); the suite sends no `Referer` and fetches the form first, so PHP passes. A request that
   did not come from the form's own page (a sign-in form posting to `forgot-password`) is sent by PHP to the page it
   did come from. Not exploitable as an open redirect: a cross-site
   `POST` carries no token and is a `419` first.
5. PHP also takes the token from an `X-XSRF-TOKEN` header holding Laravel's encrypted `XSRF-TOKEN` cookie value; the
   admin sets no such cookie (`PreventRequestForgery.php:13-16`). Not part of the contract.
6. The sign-in page says when no account exists yet, pointing at `mainstay:user` (`LoginController.php:29-31`).
   Unspecified: it tells a visitor only that the server is empty.
