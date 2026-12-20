//! Choosing a password through a mailed link: a reset's and an invitation's alike.

use laravel::db;
use laravel::prelude::*;
use laravel::view::View;

use crate::identity::links::{self, percent_encoded};
use crate::identity::user::Users;
use crate::identity::{ADMIN_PREFIX, email, password};
use crate::routes::admin::{FORGOT_PASSWORD_PATH, LOGIN_PATH};

const SHORTEST_PASSWORD: usize = 8;
const NEEDS_THE_LINK: &str = "Use the link from the mail, with the email it was sent to.";
const PASSWORD_RULES: &str = "Choose a password of at least 8 characters, typed twice the same.";
const LINK_REFUSED: &str = "This link has expired or been used. Ask for another.";
const SAVED: &str = "Your password is saved. Sign in with it.";

#[laravel::input]
struct Choose {
    token: Option<String>,
    email: Option<String>,
    password: Option<String>,
    password_confirmation: Option<String>,
}

#[laravel::query]
pub struct Prefill {
    #[default]
    email: String,
}

/// The form, whatever the token: the `POST` decides.
pub async fn create(Params(token): Params<String>, Query(prefill): Query<Prefill>) -> View {
    view(
        "admin.reset-password",
        data! { token, email => prefill.email, admin_path => ADMIN_PREFIX },
    )
}

pub async fn store(request: Request) -> laravel::Result<Redirect> {
    let Ok(form) = request.parse::<Choose>() else {
        return Ok(Redirect::to(FORGOT_PASSWORD_PATH).with("error", NEEDS_THE_LINK));
    };
    let typed_email = form.email.as_deref().map(email::trimmed).unwrap_or_default();
    let back = form_address(form.token.as_deref(), typed_email);
    let (Some(token), false) = (
        form.token.as_deref().filter(|token| !token.is_empty()),
        typed_email.is_empty(),
    ) else {
        return Ok(Redirect::to(back).with("error", NEEDS_THE_LINK));
    };

    let new_password = form.password.unwrap_or_default();
    let is_acceptable = !password::is_blank(&new_password)
        && new_password.chars().count() >= SHORTEST_PASSWORD
        && form.password_confirmation.as_deref() == Some(new_password.as_str());

    if !is_acceptable {
        return Ok(Redirect::to(back).with("error", PASSWORD_RULES));
    }

    // Made before the link is looked at, so a link that is not good costs what one that is does.
    let hash = password::make(&new_password).await?;
    let chosen = match email::normalized(typed_email) {
        Some(email) => choose_password(&email, token, hash).await?,
        None => false,
    };

    if !chosen {
        return Ok(Redirect::to(back).with("error", LINK_REFUSED));
    }

    Ok(Redirect::to(LOGIN_PATH).with("status", SAVED))
}

/// Spends the account's link and stores the hash together, so neither happens alone.
async fn choose_password(email: &str, token: &str, hash: String) -> laravel::Result<bool> {
    db::transaction(async |_| {
        let Some(user) = Users::find_by_email(email).await? else {
            return Ok(false);
        };

        if !links::redeem(user.id, token).await? {
            return Ok(false);
        }

        Users::set_password(user.id, hash).await?;

        Ok(true)
    })
    .await
}

/// The form a refusal goes back to, built from what was typed and so encoded; the sign-in page's sibling when
/// there is no token to name it.
fn form_address(token: Option<&str>, email: &str) -> String {
    match token.filter(|token| !token.is_empty()) {
        Some(token) => format!(
            "{ADMIN_PREFIX}/reset-password/{}?email={}",
            percent_encoded(token),
            percent_encoded(email)
        ),
        None => FORGOT_PASSWORD_PATH.to_owned(),
    }
}
