use laravel::console::{Console, command};

use crate::identity::user::Users;
use crate::identity::{email, password};

const SHORTEST_PASSWORD: usize = 8;

/// Make an account that can sign in to the admin. Its password is asked for twice and never taken as an argument.
#[command("mainstay:user")]
pub async fn mainstay_user(
    /// The account's email address.
    email: String,
    /// The role it holds.
    #[arg(long)]
    role: String,
    /// The name the admin shows for it.
    #[arg(long)]
    name: Option<String>,
    console: &mut Console,
) -> laravel::Result<()> {
    let email = email::normalized(&email).ok_or_else(|| laravel::Error::msg("that is not an email address"))?;
    let name = name.unwrap_or_else(|| email.clone());
    let chosen = console.password("Password").required(true).await?;
    let again = console.password("Password again").required(true).await?;

    if chosen != again {
        return Err(laravel::Error::msg("the two passwords differ"));
    }

    if chosen.chars().count() < SHORTEST_PASSWORD {
        return Err(laravel::Error::msg("a password has at least 8 characters"));
    }

    let id = Users::create(&name, &email, &role, password::make(&chosen).await?).await?;

    console.info(format!("Account {id} is made."));

    Ok(())
}
