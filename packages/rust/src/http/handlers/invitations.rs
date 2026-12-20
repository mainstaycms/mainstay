//! Inviting an account that has no password to choose one.

use laravel::auth::Authenticated;
use laravel::prelude::*;

use crate::access::holdings;
use crate::content;
use crate::identity::ADMIN_PREFIX;
use crate::identity::mail;
use crate::identity::user::{User, Users};

const HAS_A_PASSWORD: &str =
    "That account has chosen a password already. A forgotten one is reset from the sign-in page.";
const NOT_MAILED: &str = "The invitation could not be mailed.";
const MAILED: &str = "Invitation mailed.";

/// Needs `manage_users`, which an account without is told is nothing here; and an account that holds all the
/// invited one will hold.
pub async fn store(
    Authenticated(inviter): Authenticated<User>,
    Params(id): Params<String>,
) -> laravel::Result<Redirect> {
    let mine = holdings::of(inviter.id).await?.filter(|mine| mine.may_manage_users());
    let (Some(mine), Some(id)) = (mine, account_id(&id)) else {
        laravel::abort!(404);
    };
    let Some(invited) = Users::find_by_id(id).await? else {
        laravel::abort!(404);
    };
    let theirs = holdings::of(invited.id).await?.unwrap_or_default();

    if !mine.covers(&theirs, content::types()) {
        laravel::abort!(403);
    }

    if invited.has_password() {
        return Ok(Redirect::to(ADMIN_PREFIX).with("error", HAS_A_PASSWORD));
    }

    // The account and its link are made; the framework's mail span records why the mail failed.
    if mail::send_invitation(&invited, &inviter.name).await.is_err() {
        return Ok(Redirect::to(format!("{ADMIN_PREFIX}/users/{id}")).with("error", NOT_MAILED));
    }

    Ok(Redirect::to(format!("{ADMIN_PREFIX}/users/{id}")).with("status", MAILED))
}

/// The digits of a path's id and nothing else: no sign, no space, and no number too large to be an account's.
fn account_id(text: &str) -> Option<i64> {
    text.bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| text.parse().ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_digits_name_an_account() {
        assert_eq!(account_id("1010"), Some(1010));
        assert_eq!(account_id("01010"), Some(1010));

        for bad in [
            "",
            "+1010",
            "-1",
            "1e3",
            "1010 ",
            "abc",
            "99999999999999999999",
            "\u{661}\u{660}",
        ] {
            assert_eq!(account_id(bad), None, "{bad:?}");
        }
    }
}
