use laravel::console::{Console, command};

use crate::content::{self, paths, sync};

/// Create the tables and columns the declared content types are missing, and the paths.
#[command("mainstay:sync")]
pub async fn mainstay_sync(console: &mut Console) -> laravel::Result<()> {
    let done = sync::sync(content::types()).await?;

    if done.is_empty() {
        console.info("The database already matches the declared types.");
    }

    for change in done {
        console.success(change);
    }

    for problem in paths::fill_in(content::types()).await? {
        console.warn(problem);
    }

    Ok(())
}
