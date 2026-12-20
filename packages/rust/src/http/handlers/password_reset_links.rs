//! Asking for a link to choose a new password.

use laravel::prelude::*;
use laravel::view::View;

use crate::identity::user::Users;
use crate::identity::{ADMIN_PREFIX, email, mail};
use crate::routes::admin::FORGOT_PASSWORD_PATH;

const NEEDS_AN_EMAIL: &str = "Enter your email address.";
const ASKED: &str = "If that email has an account, a link to choose a new password is on its way.";

#[laravel::input]
struct Ask {
    email: Option<String>,
}

pub async fn create() -> View {
    view("admin.forgot-password", data! { admin_path => ADMIN_PREFIX })
}

/// One answer whoever the email is, in words and in time: the lookup and the mail happen after it.
pub async fn store(request: Request) -> laravel::Result<Redirect> {
    let Some(email) = request
        .parse::<Ask>()
        .ok()
        .and_then(|form| form.email)
        .as_deref()
        .and_then(email::normalized)
    else {
        return Ok(Redirect::to(FORGOT_PASSWORD_PATH).with("error", NEEDS_AN_EMAIL));
    };

    laravel::task::background(async move {
        if let Some(user) = Users::find_by_email(&email).await? {
            mail::send_reset_link(&user).await?;
        }

        Ok(())
    })?;

    Ok(Redirect::to(FORGOT_PASSWORD_PATH).with("status", ASKED))
}
