//! Who signs in to the admin: how a password is kept and checked, the sign-in throttle, the mailed links that
//! choose a password, and the mail itself. `contract/identity.md` is the specification.

pub mod account_change;
pub mod email;
pub mod fixtures;
pub mod links;
pub mod mail;
pub mod password;
pub mod phc;
pub mod smtp;
pub mod throttle;
pub mod user;

/// Where the admin lives, at the root of the host.
pub const ADMIN_PREFIX: &str = "/admin";
