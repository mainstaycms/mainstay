//! The mailed links that choose a password, a reset's and an invitation's alike. An account has at most one good
//! link: a new one replaces it. Stored as the SHA-384 of the token, never the token.

use laravel::db::{self, col, values};
use laravel::time::Timestamp;

use super::password::is_equal;
use crate::access::token;
use crate::content::store;

pub const LINKS_TABLE: &str = "mainstay_password_reset_tokens";
pub const LIFETIME_MINUTES: i64 = 60;
/// The form field holding the token, which is compared as sent.
pub const TOKEN_FIELD: &str = "token";
const RESEND_AFTER_SECONDS: i64 = 60;
/// 238 bits, letters and digits.
const TOKEN_LENGTH: usize = 40;

/// How a new link treats the account's last.
#[derive(Clone, Copy)]
pub enum Replace {
    /// An invitation always mails a new link.
    Always,
    /// A reset asked for again within a minute mails nothing, and the earlier link stays good.
    UnlessMadeInTheLastMinute,
}

/// Makes the account's link and returns its token, or `None` where a link made a moment ago is kept.
pub async fn issue(user_id: i64, replace: Replace) -> laravel::Result<Option<String>> {
    let token = laravel::str::random(TOKEN_LENGTH);
    let row = values! { user_id: user_id, token: token::hash(token.as_bytes()), created_at: store::now()? };

    match replace {
        Replace::Always => {
            db::table(LINKS_TABLE)
                .upsert(row, ["user_id"], ["token", "created_at"])
                .await?;
        }
        Replace::UnlessMadeInTheLastMinute => {
            // The two statements are each atomic: the unique `user_id` lets one asker in at a time.
            let cutoff = Timestamp::from_second(store::now()?.as_second() - RESEND_AFTER_SECONDS)?;

            db::table(LINKS_TABLE)
                .filter(col("user_id").eq(user_id) & col("created_at").le(cutoff))
                .delete()
                .await?;

            if db::table(LINKS_TABLE).insert_or_ignore(row).await? == 0 {
                return Ok(None);
            }
        }
    }

    Ok(Some(token))
}

/// Ends the account's link, which an email change does: a link names whoever holds the address it was mailed to.
pub async fn forget(user_id: i64) -> laravel::Result<()> {
    db::table(LINKS_TABLE)
        .filter(col("user_id").eq(user_id))
        .delete()
        .await?;

    Ok(())
}

#[derive(db::FromRow)]
struct Stored {
    token: String,
    created_at: Timestamp,
}

/// Uses the link up if the token is the account's good one, and says whether it was. Run in the transaction
/// that then writes the password, so a link is never spent for nothing.
pub async fn redeem(user_id: i64, token: &str) -> laravel::Result<bool> {
    let Some(stored) = db::table(LINKS_TABLE)
        .select(["token", "created_at"])
        .filter(col("user_id").eq(user_id))
        .first::<Stored>()
        .await?
    else {
        return Ok(false);
    };
    let age = store::now()?.as_second() - stored.created_at.as_second();
    let is_good =
        is_equal(stored.token.as_bytes(), token::hash(token.as_bytes()).as_bytes()) && age < LIFETIME_MINUTES * 60;

    if !is_good {
        return Ok(false);
    }

    // Two requests with one token: only the one that deletes the row is let through.
    let spent = db::table(LINKS_TABLE)
        .filter(col("user_id").eq(user_id) & col("token").eq(stored.token))
        .delete()
        .await?;

    Ok(spent == 1)
}

/// The address that chooses a password, at the configured origin and never at the host a request named.
pub fn address(token: &str, email: &str) -> String {
    format!(
        "{}{}/reset-password/{}?email={}",
        laravel::config().app.url.trim_end_matches('/'),
        super::ADMIN_PREFIX,
        percent_encoded(token),
        percent_encoded(email)
    )
}

/// Everything but letters, digits and `-._~`, which is what a path segment and a query value both hold safely.
pub fn percent_encoded(text: &str) -> String {
    text.bytes().fold(String::new(), |mut out, byte| {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }

        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_plainly_safe_is_percent_encoded() {
        assert_eq!(percent_encoded("a+b@example.test"), "a%2Bb%40example.test");
        assert_eq!(percent_encoded("../é /?#"), "..%2F%C3%A9%20%2F%3F%23");
        assert_eq!(percent_encoded("Ab0-._~"), "Ab0-._~");
    }
}
