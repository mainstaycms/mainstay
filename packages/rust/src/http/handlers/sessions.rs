//! Signing in and out of the admin.

use laravel::auth::Auth;
use laravel::prelude::*;

use crate::http::middleware::admin_session::{INTENDED, is_inside_admin};
use crate::identity::user::{User, Users};
use crate::identity::{ADMIN_PREFIX, email, password, throttle};
use crate::routes::admin::LOGIN_PATH;

const NOT_THE_ACCOUNT: &str = "That email and password do not match an account.";
const NEEDS_BOTH: &str = "Enter your email address and your password.";
const TOO_MANY: &str = "Too many attempts. Try again in a minute.";

#[laravel::input]
struct SignIn {
    email: Option<String>,
    password: Option<String>,
    remember: Option<String>,
}

pub async fn create(auth: Auth<User>) -> laravel::Result<Response> {
    if auth.check().await? {
        return Ok(Redirect::to(ADMIN_PREFIX).into_response());
    }

    Ok(view("admin.login", data! { admin_path => ADMIN_PREFIX }).into_response())
}

/// A wrong password, an email no account has and an account with no password are one answer, in words and in time.
pub async fn store(auth: Auth<User>, request: Request) -> laravel::Result<Redirect> {
    // A form that does not parse goes to the sign-in page, never back to a `Referer`.
    let Ok(form) = request.parse::<SignIn>() else {
        return Ok(refused(NEEDS_BOTH));
    };
    let (Some(email), Some(password)) = (
        form.email.as_deref().and_then(email::normalized),
        form.password.filter(|password| !password::is_blank(password)),
    ) else {
        return Ok(refused(NEEDS_BOTH));
    };

    let key = throttle::key(&email, request.ip());

    if !throttle::take(&key).await? {
        return Ok(refused(TOO_MANY));
    }

    let user = Users::find_by_email(&email).await?;
    let checked = password::check(&password, user.as_ref().and_then(User::stored_password)).await?;

    let Some(user) = user.filter(|_| checked.matches) else {
        return Ok(refused(NOT_THE_ACCOUNT));
    };

    // A hash of other costs is written again at the contract's, before the session records its fingerprint.
    let user = if checked.is_current {
        user
    } else {
        Users::set_password(user.id, password::make(&password).await?).await?;
        Users::find_by_id(user.id).await?.unwrap_or(user)
    };

    throttle::clear(&key).await?;
    auth.login(&user).remember(is_ticked(form.remember.as_deref())).await?;

    Ok(Redirect::to(address_after_sign_in(request.session()?)))
}

pub async fn destroy(auth: Auth<User>) -> laravel::Result<Redirect> {
    auth.logout().await?;

    Ok(Redirect::to(LOGIN_PATH))
}

fn refused(message: &'static str) -> Redirect {
    Redirect::to(LOGIN_PATH).with("error", message)
}

fn is_ticked(value: Option<&str>) -> bool {
    value.is_some_and(|value| ["1", "true", "on", "yes"].contains(&value.to_ascii_lowercase().as_str()))
}

fn address_after_sign_in(session: &Session) -> String {
    session
        .pull::<String>(INTENDED)
        .filter(|address| is_inside_admin(address))
        .unwrap_or_else(|| ADMIN_PREFIX.to_owned())
}
