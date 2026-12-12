//! API tokens. A secret is shown once, when it is made; only its SHA-384 is stored.

use laravel::db::{self, Json, col, values};
use sha2::{Digest, Sha384};

use super::capability::{self, Account, EVERYTHING};
use super::{ROLES_TABLE, TOKENS_TABLE, USERS_TABLE};
use crate::content::content_type::ContentType;
use crate::content::draft::DraftOf;
use crate::content::owner::Owner;

const SECRET_PREFIX: &str = "mst_";
const SECRET_RANDOM_LENGTH: usize = 48;
const LONGEST_NAME: usize = 255;

/// What a stored token allows: its account as it is now, limited to the token's capabilities.
pub struct Grant {
    pub account_id: i64,
    account: Account,
    limit: Vec<String>,
}

impl Grant {
    pub fn may_edit(&self, content_type: &ContentType) -> bool {
        self.account.may_edit(&self.limit, content_type)
    }

    pub fn may_create(&self, content_type: &ContentType) -> bool {
        self.account.may_create(&self.limit, content_type)
    }

    pub fn may_write_global(&self, global: &ContentType) -> bool {
        self.account.may_write_global(&self.limit, global)
    }

    /// Whether it may save, read and discard the draft.
    pub fn may_save_draft(&self, content_type: &ContentType, of: DraftOf) -> bool {
        let is_of_live_entry = matches!(of, DraftOf::Entry(_));

        self.account
            .may_save_draft(&self.limit, content_type, is_of_live_entry, self.owns(of))
    }

    pub fn may_publish_draft(&self, content_type: &ContentType, of: DraftOf) -> bool {
        self.account.may_publish_draft(&self.limit, content_type, self.owns(of))
    }

    /// A global is nobody's, and a new entry's draft being started is its starter's.
    fn owns(&self, of: DraftOf) -> bool {
        match of {
            DraftOf::Entry(owner) | DraftOf::NewEntry(Some(owner)) => owner.is_account(self.account_id),
            DraftOf::NewEntry(None) | DraftOf::Global => true,
        }
    }

    pub fn may_update(&self, content_type: &ContentType, owner: Owner) -> bool {
        self.account
            .may_update(&self.limit, content_type, owner.is_account(self.account_id))
    }

    pub fn may_delete(&self, content_type: &ContentType, owner: Owner) -> bool {
        self.account
            .may_delete(&self.limit, content_type, owner.is_account(self.account_id))
    }
}

/// The SHA-384 of the whole secret, as lowercase hex.
pub fn hash(secret: &[u8]) -> String {
    Sha384::digest(secret)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The token a secret is, looked up by its hash, so the secret is compared with nothing stored.
pub async fn find(secret: &[u8]) -> laravel::Result<Option<Grant>> {
    if !secret.starts_with(SECRET_PREFIX.as_bytes()) {
        return Ok(None);
    }

    let rows = db::table(TOKENS_TABLE)
        .join(USERS_TABLE, col("mainstay_users.id").eq(col("mainstay_tokens.user_id")))
        .join(ROLES_TABLE, col("mainstay_roles.id").eq(col("mainstay_users.role_id")))
        .filter(col("mainstay_tokens.token").eq(hash(secret)))
        .select([
            "mainstay_users.id as account_id",
            "mainstay_tokens.capabilities as token_capabilities",
            "mainstay_roles.capabilities as role_capabilities",
            "mainstay_users.grants",
            "mainstay_users.denials",
        ])
        .into_query()
        .select()
        .await?;
    let Some(row) = rows.first() else {
        return Ok(None);
    };
    let names = |column| row.try_get::<Json<Vec<String>>>(column).map(|json| json.0);

    Ok(Some(Grant {
        account_id: row.try_get("account_id")?,
        account: Account {
            role: names("role_capabilities")?,
            grants: names("grants")?,
            denials: names("denials")?,
        },
        limit: names("token_capabilities")?,
    }))
}

/// Makes a token for the account with this email, on the server's authority, and returns its
/// secret.
///
/// # Errors
///
/// Stores nothing for an email with no account, a blank or overlong name, or a capability that
/// nothing derives or that the account cannot hand out.
pub async fn issue(
    email: &str,
    name: &str,
    capabilities: Vec<String>,
    types: &[ContentType],
) -> laravel::Result<String> {
    let name = checked_name(name)?;
    let (user_id, account) = account_of(&email.to_lowercase())
        .await?
        .ok_or_else(|| laravel::Error::msg(format!("`{}` has no account", email.escape_debug())))?;
    let capabilities = checked_capabilities(capabilities, &account, types).map_err(laravel::Error::msg)?;
    let secret = new_secret();

    db::table(TOKENS_TABLE)
        .insert(values! {
            user_id: user_id,
            name: name,
            token: hash(secret.as_bytes()),
            capabilities: Json(capabilities),
        })
        .await?;

    Ok(secret)
}

fn new_secret() -> String {
    // Drawn from the operating system's secure generator...
    format!("{SECRET_PREFIX}{}", laravel::str::random(SECRET_RANDOM_LENGTH))
}

async fn account_of(email: &str) -> laravel::Result<Option<(i64, Account)>> {
    let rows = db::table(USERS_TABLE)
        .join(ROLES_TABLE, col("mainstay_roles.id").eq(col("mainstay_users.role_id")))
        .filter(col("mainstay_users.email").eq(email))
        .select([
            "mainstay_users.id",
            "mainstay_users.email",
            "mainstay_users.grants",
            "mainstay_users.denials",
            "mainstay_roles.capabilities",
        ])
        .into_query()
        .select()
        .await?;

    for row in &rows {
        // MySQL's collation also matches another spelling, accents included...
        if row.try_get::<String>("email")? != email {
            continue;
        }

        let names = |column| row.try_get::<Json<Vec<String>>>(column).map(|json| json.0);
        let account = Account {
            role: names("capabilities")?,
            grants: names("grants")?,
            denials: names("denials")?,
        };

        return Ok(Some((row.try_get("id")?, account)));
    }

    Ok(None)
}

fn checked_name(name: &str) -> laravel::Result<&str> {
    let is_overlong = name.chars().count() > LONGEST_NAME;
    let trimmed = name.trim();

    if trimmed.is_empty() || is_overlong {
        return Err(laravel::Error::msg(format!(
            "a token's name is 1 to {LONGEST_NAME} characters and not blank"
        )));
    }

    Ok(trimmed)
}

/// The list to store: without repeats, and `*` alone where it holds `*`.
fn checked_capabilities(
    mut capabilities: Vec<String>,
    account: &Account,
    types: &[ContentType],
) -> Result<Vec<String>, String> {
    for name in &capabilities {
        if !capability::is_derived(name, types) {
            return Err(format!("no type derives the capability `{}`", name.escape_debug()));
        }

        if !account.may_hand_out(name, types) {
            return Err(format!("the account can't hand out `{name}`"));
        }
    }

    if capabilities.iter().any(|name| name == EVERYTHING) {
        return Ok(vec![EVERYTHING.to_owned()]);
    }

    let mut seen = std::collections::HashSet::new();
    capabilities.retain(|name| seen.insert(name.clone()));

    Ok(capabilities)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_hashed_with_sha384_in_lowercase_hex() {
        // The FIPS 180-2 test vector for "abc"...
        assert_eq!(
            hash(b"abc"),
            "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed\
             8086072ba1e7cc2358baeca134c825a7"
        );
    }

    #[test]
    fn a_new_secret_is_the_prefix_and_48_letters_and_digits() {
        let secret = new_secret();
        let random = secret.strip_prefix("mst_").expect("the prefix");

        assert_eq!(random.len(), 48);
        assert!(random.bytes().all(|byte| byte.is_ascii_alphanumeric()));
        assert_ne!(secret, new_secret());
    }

    #[test]
    fn a_name_is_counted_before_it_is_trimmed() {
        let longest = "x".repeat(LONGEST_NAME);

        assert_eq!(checked_name(&longest).ok(), Some(longest.as_str()));
        assert!(checked_name(&format!("{longest} ")).is_err());
        assert!(checked_name("   ").is_err());
    }

    #[test]
    fn repeats_are_dropped_and_everything_stands_alone() {
        let account = Account {
            role: vec![EVERYTHING.to_owned()],
            ..Account::default()
        };
        let stored = |names: &[&str]| {
            let names = names.iter().map(|name| (*name).to_owned()).collect();

            checked_capabilities(names, &account, &[])
        };

        assert_eq!(
            stored(&["manage_users", "manage_users"]),
            Ok(vec!["manage_users".to_owned()])
        );
        assert_eq!(stored(&["manage_users", "*"]), Ok(vec!["*".to_owned()]));
        assert!(stored(&["*", "nonsense"]).is_err());
    }
}
