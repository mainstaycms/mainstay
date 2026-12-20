//! Passwords kept as Argon2id at the contract's parameters, checked by the parameters the stored string names.
//! Every check and hash runs on the blocking pool, at most `MOST_AT_ONCE` together: each fills 46 MiB.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use argon2::{Algorithm, Argon2, Params, Version};
use laravel::crypt::{Cipher, Encrypter};

use super::phc::{self, CONTRACT, CONTRACT_SALT_BYTES, CONTRACT_TAG_BYTES, Costs};

const MOST_AT_ONCE: usize = 4;
// ponytail: a waiting hash polls for a place, as the MCP endpoint's bodies do; a queue would wake it.
const WAIT_FOR_A_PLACE: Duration = Duration::from_millis(5);

static HASHING: AtomicUsize = AtomicUsize::new(0);

/// Whether a password is nothing but what PHP's `trim()` takes off, which Laravel's `required` rule reads as none:
/// refused alike on signing in and on choosing one, and never counted as a failed try.
pub fn is_blank(password: &str) -> bool {
    password.trim_matches([' ', '\t', '\n', '\r', '\x0b', '\0']).is_empty()
}

/// A place among the hashes running, given back when dropped, even by a panic.
struct Place;

impl Place {
    async fn wait() -> Self {
        loop {
            if HASHING.fetch_add(1, Ordering::AcqRel) < MOST_AT_ONCE {
                return Self;
            }

            HASHING.fetch_sub(1, Ordering::AcqRel);
            laravel::task::sleep(WAIT_FOR_A_PLACE).await;
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        HASHING.fetch_sub(1, Ordering::AcqRel);
    }
}

/// What checking a password against a stored string found.
#[derive(Debug, PartialEq, Eq)]
pub struct Checked {
    pub matches: bool,
    /// Whether the stored string already has the contract's costs; if not, a sign-in may rewrite it.
    pub is_current: bool,
}

/// The PHC string of a password, with a salt of its own.
pub async fn make(password: &str) -> laravel::Result<String> {
    let salt = random_salt()?;
    let password = password.as_bytes().to_vec();
    let tag = hashed(password, salt.clone(), CONTRACT, CONTRACT_TAG_BYTES).await?;

    Ok(phc::encode(CONTRACT, &salt, &tag))
}

/// Whether the password is the stored string's. Anything stored that is no Argon2id string, or none at all,
/// matches nothing but costs as much as a check, so a sign-in does not tell whether an account exists.
pub async fn check(password: &str, stored: Option<&str>) -> laravel::Result<Checked> {
    let password = password.as_bytes().to_vec();

    let Some(parsed) = stored.and_then(phc::parse) else {
        hashed(password, vec![0; CONTRACT_SALT_BYTES], CONTRACT, CONTRACT_TAG_BYTES).await?;

        return Ok(Checked {
            matches: false,
            is_current: false,
        });
    };
    let derived = hashed(password, parsed.salt, parsed.costs, parsed.tag.len()).await?;

    Ok(Checked {
        matches: is_equal(&derived, &parsed.tag),
        is_current: parsed.costs == CONTRACT && parsed.tag.len() == CONTRACT_TAG_BYTES,
    })
}

async fn hashed(password: Vec<u8>, salt: Vec<u8>, costs: Costs, tag_bytes: usize) -> laravel::Result<Vec<u8>> {
    let _place = Place::wait().await;

    laravel::task::spawn_blocking(move || derive(&password, &salt, costs, tag_bytes)).await?
}

fn derive(password: &[u8], salt: &[u8], costs: Costs, tag_bytes: usize) -> laravel::Result<Vec<u8>> {
    let refused = |error: argon2::Error| laravel::Error::msg(format!("can't hash a password: {error}"));
    let params = Params::new(costs.memory_kib, costs.passes, costs.lanes, Some(tag_bytes)).map_err(refused)?;
    let mut tag = vec![0; tag_bytes];

    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password, salt, &mut tag)
        .map_err(refused)?;

    Ok(tag)
}

/// 16 bytes from the operating system's generator, by way of a key the framework would make.
fn random_salt() -> laravel::Result<Vec<u8>> {
    let key = Encrypter::generate_key(Cipher::Aes128Cbc);
    let encoded = key.strip_prefix("base64:").unwrap_or(&key).trim_end_matches('=');
    let salt = phc::unbase64(encoded).filter(|salt| salt.len() == CONTRACT_SALT_BYTES);

    salt.ok_or_else(|| laravel::Error::msg("can't make a salt"))
}

/// Compares without stopping at the first difference.
pub fn is_equal(left: &[u8], right: &[u8]) -> bool {
    let difference = left
        .iter()
        .zip(right)
        .fold(left.len() ^ right.len(), |acc, (a, b)| acc | usize::from(a ^ b));

    std::hint::black_box(difference) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equality_sees_every_byte_and_the_length() {
        assert!(is_equal(b"abc", b"abc"));
        assert!(!is_equal(b"abc", b"abd"));
        assert!(!is_equal(b"abc", b"ab"));
        assert!(!is_equal(b"", b"a"));
        assert!(is_equal(b"", b""));
    }

    #[test]
    fn a_hash_php_wrote_checks_here_and_a_hash_made_here_is_the_contracts_shape() {
        // From `password_hash("fake test password", PASSWORD_ARGON2ID, [47104, 1, 1])`.
        let php = "$argon2id$v=19$m=47104,t=1,p=1$YzNMWWZFZ3I0alRFVXhVTw$KEAdm2uaEJizxv18coE57tlfhEGx7kHamP0inIgXieM";
        let parsed = phc::parse(php).expect("parses");
        let derived =
            |password: &[u8]| derive(password, &parsed.salt, parsed.costs, parsed.tag.len()).expect("derives");

        assert!(is_equal(&derived(b"fake test password"), &parsed.tag));
        assert!(!is_equal(&derived(b"fake test passwore"), &parsed.tag));
        assert_eq!(parsed.costs, CONTRACT);
    }

    #[test]
    fn a_salt_is_16_fresh_bytes() {
        let (first, second) = (random_salt().expect("salt"), random_salt().expect("salt"));

        assert_eq!(first.len(), 16);
        assert_ne!(first, second);
    }
}
