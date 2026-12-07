use laravel::Application;
use laravel::db::seeder;
use laravel::foundation::ApplicationBuilder;

use crate::content::{self, sync};

/// Create a fresh application for tests, reading `.env.testing` or `.env` with the overrides below.
pub fn create() -> Application {
    configure().create()
}

pub fn configure() -> ApplicationBuilder {
    crate::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "true"),
            ("CACHE_STORE", "memory"),
            ("QUEUE_CONNECTION", "sync"),
            ("SESSION_DRIVER", "memory"),
        ])
        .refresh_database()
        .seed_once(synced_and_seeded)
}

#[seeder]
async fn synced_and_seeded() -> laravel::Result<()> {
    sync::sync(content::types()).await?;
    crate::seeders::database().await
}
