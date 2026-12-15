use laravel::console::{Console, command};

use crate::content::media::{self, size};
use crate::content::{self, paths, sync};

/// Create the tables and columns the declared content types are missing, the paths and the copies of images.
#[command("mainstay:sync")]
pub async fn mainstay_sync(console: &mut Console) -> laravel::Result<()> {
    let done = sync::sync(content::types()).await?;

    if done.is_empty() {
        console.info("The database already matches the declared types.");
    }

    for change in done {
        console.success(change);
    }

    // A size declared since an image was stored has no copy yet.
    let written = media::write_missing_copies(size::declared(content::every_field())).await?;
    if written > 0 {
        console.success(format!("wrote {written} copies of images"));
    }

    for problem in paths::fill_in(content::types()).await? {
        console.warn(problem);
    }

    Ok(())
}
