use laravel::console::{Console, command};

use crate::content::{self, sync};

/// Create the tables and columns the declared content types are missing.
#[command("mainstay:sync")]
pub async fn mainstay_sync(console: &mut Console) -> laravel::Result<()> {
    let done = sync::sync(content::types()).await?;

    if done.is_empty() {
        console.info("The database already matches the declared types.");
    }

    for change in done {
        console.success(change);
    }

    Ok(())
}
