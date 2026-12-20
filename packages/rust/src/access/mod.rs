//! Who is calling the API and what they may read, create, update and delete. Every such decision is made here.

pub mod caller;
pub mod capability;
pub mod holdings;
pub mod token;

pub const ROLES_TABLE: &str = "mainstay_roles";
pub const USERS_TABLE: &str = "mainstay_users";
pub const TOKENS_TABLE: &str = "mainstay_tokens";
