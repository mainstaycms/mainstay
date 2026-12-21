//! The account page: the account signed in changes its own name, email and password, all or nothing.

use laravel::auth::{Auth, Authenticated};
use laravel::db;
use laravel::prelude::*;
use laravel::view::View;
use serde::Serialize;

use crate::admin::frame::{Crumb, Frame};
use crate::identity::account_change::{self, Change, Submitted};
use crate::identity::user::{User, Users};
use crate::identity::{ADMIN_PREFIX, links, password, throttle};

const TITLE: &str = "Account settings";
const SAVED: &str = "Saved.";
const NOT_SAVED: &str = "Nothing was saved.";
/// What a refused change leaves for the page that follows, to show where it was typed.
const TYPED_NAME: &str = "account.typed_name";
const TYPED_EMAIL: &str = "account.typed_email";
/// More than the page lets a field hold, so a body of any size keeps the session small.
const MOST_TYPED_CHARACTERS: usize = 1024;
/// The cookie the session guard remembers a browser with.
const REMEMBER_COOKIE: &str = "remember_web";

#[laravel::input]
struct Form {
    name: Option<String>,
    email: Option<String>,
    password: Option<String>,
    password_confirmation: Option<String>,
    current_password: Option<String>,
}

#[derive(Serialize)]
struct Account {
    frame: Frame,
    name: String,
    email: String,
    role: String,
}

pub async fn show(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<View> {
    let session = request.session()?;
    let name = session.get::<String>(TYPED_NAME).unwrap_or_else(|| user.name.clone());
    let email = session.get::<String>(TYPED_EMAIL).unwrap_or_else(|| user.email.clone());
    let role = Users::role_name(user.id).await?.unwrap_or_default();
    let frame = Frame::of(&user, Some(request.path()), Some(TITLE), vec![Crumb::here(TITLE)]).await?;

    Ok(view(
        "admin.account",
        Account {
            frame,
            name,
            email,
            role: capitalized(&role),
        },
    ))
}

/// One change or none, and the answer is always the page again, showing what happened.
pub async fn update(
    auth: Auth<User>,
    Authenticated(user): Authenticated<User>,
    request: Request,
) -> laravel::Result<Redirect> {
    let Ok(form) = request.parse::<Form>() else {
        return Ok(Redirect::to(page()).with("error", NOT_SAVED));
    };
    let submitted = Submitted {
        name: form.name,
        email: form.email,
        password: form.password,
        password_confirmation: form.password_confirmation,
        current_password: form.current_password,
    };
    let (name, typed_email) = typed(&submitted);

    match saved(&user, &submitted, request.ip()).await? {
        Ok(had_new_password) => {
            if had_new_password {
                stay_signed_in(&auth, &user, &request).await?;
            }

            Ok(Redirect::to(page()).with("status", SAVED))
        }
        Err(reason) => Ok(Redirect::to(page())
            .with("error", reason)
            .with(TYPED_NAME, shortened(&name))
            .with(TYPED_EMAIL, shortened(&typed_email))),
    }
}

/// Judges the form as PHP does, in its order, and writes it when it holds. `Ok(Err(reason))` is a refusal;
/// the inner flag says whether a new password was chosen.
async fn saved(
    user: &User,
    submitted: &Submitted,
    address: std::net::IpAddr,
) -> laravel::Result<Result<bool, &'static str>> {
    let asked = match account_change::asked(submitted) {
        Ok(asked) => asked,
        Err(reason) => return Ok(Err(reason)),
    };
    let key = throttle::account_key(user.id, address);

    let needs_current = account_change::needs_current_password(&asked, &user.email);

    if needs_current {
        // A locked check looks at nothing: the answer is a wrong password's, so the lock tells a guesser nothing.
        let given = if throttle::is_locked(&key).await? {
            None
        } else {
            submitted.current_password.as_deref()
        };
        let is_right = password::check(
            given.unwrap_or_default(),
            user.stored_password().filter(|_| given.is_some()),
        )
        .await?
        .matches;

        if !is_right {
            throttle::fail(&key).await?;

            return Ok(Err(account_change::WRONG_CURRENT_PASSWORD));
        }
    }

    let change = match account_change::checked(submitted, asked) {
        Ok(change) => change,
        Err(reason) => return Ok(Err(reason)),
    };
    let has_new_password = change.new_password.is_some();

    if let Err(reason) = write(user, change).await? {
        return Ok(Err(reason));
    }

    if needs_current {
        throttle::clear(&key).await?;
    }

    Ok(Ok(has_new_password))
}

/// The email is another account's, or the write succeeds, as one.
async fn write(user: &User, change: Change) -> laravel::Result<Result<(), &'static str>> {
    let is_taken_by_another = async |email: &str| -> laravel::Result<bool> {
        Ok(Users::find_by_email(email)
            .await?
            .is_some_and(|other| other.id != user.id))
    };

    if is_taken_by_another(&change.email).await? {
        return Ok(Err(account_change::EMAIL_TAKEN));
    }

    let hash = match &change.new_password {
        Some(chosen) => Some(password::make(chosen).await?),
        None => None,
    };
    let is_moved = change.email != user.email;
    let written = db::transaction(async |_| {
        Users::update_own(user.id, &change.name, &change.email, hash).await?;

        if is_moved {
            links::forget(user.id).await?;
        }

        Ok(())
    })
    .await;

    // A second change to the same address that got there first leaves this one refused, not failed.
    if written.is_err() && is_taken_by_another(&change.email).await? {
        return Ok(Err(account_change::EMAIL_TAKEN));
    }

    written.map(Ok)
}

/// This browser goes on signed in, with a remember cookie if it had one; every other session and cookie holds the
/// old password's fingerprint and ends.
async fn stay_signed_in(auth: &Auth<User>, user: &User, request: &Request) -> laravel::Result<()> {
    let Some(fresh) = Users::find_by_id(user.id).await? else {
        return Ok(());
    };

    auth.login(&fresh)
        .remember(request.cookie(REMEMBER_COOKIE).is_some())
        .await
}

fn page() -> String {
    format!("{ADMIN_PREFIX}/account")
}

/// What the form's name and email hold, trimmed, for the page to show again.
fn typed(submitted: &Submitted) -> (String, String) {
    let trimmed =
        |field: &Option<String>| crate::identity::email::trimmed(field.as_deref().unwrap_or_default()).to_owned();

    (trimmed(&submitted.name), trimmed(&submitted.email))
}

fn shortened(text: &str) -> String {
    text.chars().take(MOST_TYPED_CHARACTERS).collect()
}

fn capitalized(name: &str) -> String {
    let mut letters = name.chars();

    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}
