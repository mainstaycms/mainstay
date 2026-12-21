//! The sign-in throttle: five tries for an email from one address in the minute that began with the first, counted
//! before the password is looked at so tries made at once cannot all be looked at. A success clears the count.

use std::net::IpAddr;

use laravel::cache;
use laravel::time::ToSpan;
use sha2::{Digest, Sha256};

const MOST_TRIES: i64 = 5;

/// Names who is throttled without keeping the email in the cache: the email as accounts store it, and the
/// address the framework trusts (a proxy's headers only where trusted proxies are configured).
pub fn key(email: &str, address: IpAddr) -> String {
    let digest: String = Sha256::digest(format!("{email}|{address}"))
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();

    format!("mainstay-login:{digest}")
}

/// As [`key`], for the current-password check of the account with this id, which its page counts apart from any
/// sign-in: the form's email does not split it.
pub fn account_key(user_id: i64, address: IpAddr) -> String {
    key(&format!("account:{user_id}"), address)
}

/// Whether the failures counted for this key have used up the minute.
pub async fn is_locked(key: &str) -> laravel::Result<bool> {
    Ok(cache::get::<i64>(key)
        .await?
        .is_some_and(|failures| failures >= MOST_TRIES))
}

/// Counts a failure, whose minute is the one that began with the first.
pub async fn fail(key: &str) -> laravel::Result<()> {
    cache::increment_or_add(key, 1, 1.minute()).await?;

    Ok(())
}

/// Counts a try, and says whether it may go on to the password.
pub async fn take(key: &str) -> laravel::Result<bool> {
    Ok(cache::increment_or_add(key, 1, 1.minute()).await? <= MOST_TRIES)
}

pub async fn clear(key: &str) -> laravel::Result<()> {
    cache::forget(key).await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_holds_neither_the_email_nor_the_address_and_differs_by_either() {
        let here: IpAddr = "203.0.113.5".parse().unwrap();
        let there: IpAddr = "203.0.113.6".parse().unwrap();
        let key_ = key("a@example.test", here);

        assert!(!key_.contains("example") && !key_.contains("203"));
        assert_eq!(key_, key("a@example.test", here));
        assert_ne!(key_, key("b@example.test", here));
        assert_ne!(key_, key("a@example.test", there));
    }
}
