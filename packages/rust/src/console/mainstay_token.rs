use laravel::console::{Console, command};

use crate::access::token;
use crate::content;

/// Make an API token for an account. Its secret is shown this once.
#[command("mainstay:token")]
pub async fn mainstay_token(
    /// The account the token works for.
    email: String,
    /// What the token is for.
    name: String,
    /// A capability it holds, once per capability; none still reads, `*` is all the account holds.
    #[arg(long)]
    capability: Vec<String>,
    console: &mut Console,
) -> laravel::Result<()> {
    let secret = token::issue(&email, &name, capability, content::types()).await?;

    console.info("The token, shown this once:");
    // Not `console.line`, which `--quiet` would drop, leaving a stored token nobody has.
    println!("{secret}");

    Ok(())
}
