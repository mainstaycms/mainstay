//! The accounts of `contract/fixtures/identity.json`, which the seed command loads after the seed file. Their
//! passwords are public: never load the file into anything real.

use serde::Deserialize;

use crate::content::seed::SeedRole;

#[derive(Debug, Deserialize)]
pub struct IdentityFile {
    pub roles: Vec<SeedRole>,
    pub users: Vec<FixtureUser>,
}

#[derive(Debug, Deserialize)]
pub struct FixtureUser {
    pub id: i64,
    pub email: String,
    pub name: String,
    pub role: String,
    #[serde(default)]
    pub grants: Vec<String>,
    #[serde(default)]
    pub denials: Vec<String>,
    /// `None` is an account invited and not signed up.
    pub password: Option<String>,
}
