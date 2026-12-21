//! The account the admin's session guard signs in, and where the guard finds it.

use laravel::auth::{Authenticatable, UserProvider};
use laravel::container::singleton;
use laravel::db::{self, FromRow, Json, col, values};
use laravel::hash::PasswordHash;

use crate::access::{ROLES_TABLE, USERS_TABLE};

#[derive(Clone, FromRow)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    password: Option<PasswordHash>,
    remember_token: Option<String>,
}

impl User {
    /// The stored hash, which only a password check reads.
    pub fn stored_password(&self) -> Option<&str> {
        self.password.as_ref().map(PasswordHash::as_str)
    }

    pub fn has_password(&self) -> bool {
        self.password.is_some()
    }
}

// The guard keeps a fingerprint of the stored hash in every session and remember cookie, so a changed hash ends
// them all: that is how a changed password ends every other session.
impl Authenticatable for User {
    type Id = i64;

    fn auth_id(&self) -> i64 {
        self.id
    }

    fn auth_password(&self) -> Option<&PasswordHash> {
        self.password.as_ref()
    }

    fn remember_token(&self) -> Option<&str> {
        self.remember_token.as_deref().filter(|token| !token.is_empty())
    }
}

const COLUMNS: [&str; 5] = ["id", "name", "email", "password", "remember_token"];

/// Finds accounts for the session guard and the handlers.
#[singleton]
pub struct Users;

impl Users {
    pub async fn find_by_id(id: i64) -> laravel::Result<Option<User>> {
        db::table(USERS_TABLE)
            .select(COLUMNS)
            .filter(col("id").eq(id))
            .first()
            .await
    }

    /// The account with this email, which must be as stored: MySQL's collation also matches other spellings.
    pub async fn find_by_email(email: &str) -> laravel::Result<Option<User>> {
        let candidates: Vec<User> = db::table(USERS_TABLE)
            .select(COLUMNS)
            .filter(col("email").eq(email))
            .get()
            .await?;

        Ok(candidates.into_iter().find(|user| user.email == email))
    }

    /// The first account of a site, made on the server with its password already hashed. Returns its id.
    pub async fn create(name: &str, email: &str, role: &str, hash: String) -> laravel::Result<i64> {
        let role_id: i64 = db::table(ROLES_TABLE)
            .filter(col("name").eq(role))
            .value("id")
            .await?
            .ok_or_else(|| laravel::Error::msg(format!("no role `{}`", role.escape_debug())))?;

        db::table(USERS_TABLE)
            .insert_get_id(
                values! {
                    name: name,
                    email: email,
                    role_id: role_id,
                    grants: Json(Vec::<String>::new()),
                    denials: Json(Vec::<String>::new()),
                    password: hash,
                },
                "id",
            )
            .await
    }

    /// Stores a new hash and a new remember token with it, so a device remembered with the old password is
    /// signed out with it.
    pub async fn set_password(id: i64, hash: String) -> laravel::Result<()> {
        let token = laravel::str::random(REMEMBER_TOKEN_LENGTH);

        db::table(USERS_TABLE)
            .filter(col("id").eq(id))
            .update(values! { password: hash, remember_token: token })
            .await?;

        Ok(())
    }
}

impl Users {
    /// The name of the account's role.
    pub async fn role_name(id: i64) -> laravel::Result<Option<String>> {
        db::table(USERS_TABLE)
            .join(ROLES_TABLE, col("mainstay_roles.id").eq(col("mainstay_users.role_id")))
            .filter(col("mainstay_users.id").eq(id))
            .value("mainstay_roles.name")
            .await
    }

    /// An account's own name and email, and its password where it chose one, with the remember token that ends
    /// every remember cookie. One statement, so a change is whole.
    pub async fn update_own(id: i64, name: &str, email: &str, new_hash: Option<String>) -> laravel::Result<()> {
        let mut row = values! { name: name, email: email };

        if let Some(hash) = new_hash {
            row = row
                .set("password", hash)
                .set("remember_token", laravel::str::random(REMEMBER_TOKEN_LENGTH));
        }

        db::table(USERS_TABLE).filter(col("id").eq(id)).update(row).await?;

        Ok(())
    }
}

const REMEMBER_TOKEN_LENGTH: usize = 60;

impl UserProvider for Users {
    type User = User;

    async fn find(&self, id: &i64) -> laravel::Result<Option<User>> {
        Self::find_by_id(*id).await
    }

    async fn find_for_login(&self, login: &str) -> laravel::Result<Option<User>> {
        Self::find_by_email(login).await
    }

    async fn update_password(&self, user: &User, password: &PasswordHash) -> laravel::Result<()> {
        Self::set_password(user.id, password.as_str().to_owned()).await
    }

    async fn update_remember_token(&self, user: &User, token: &str) -> laravel::Result<()> {
        db::table(USERS_TABLE)
            .filter(col("id").eq(user.id))
            .update(values! { remember_token: token })
            .await?;

        Ok(())
    }
}
