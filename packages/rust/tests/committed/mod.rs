//! A database of its own beside `DATABASE_URL`'s, for the tests of what only committed writes show.

use laravel::Application;
use laravel::config::Env;

fn scratch_database_url() -> String {
    let url: String = Env::from_process().get("DATABASE_URL").expect("DATABASE_URL");

    let (address, options) = url.split_once('?').unwrap_or((&url, ""));

    // The options stay, so the writes are tried on the SQLite settings the app is run with.
    if url.starts_with("sqlite:") {
        return format!(
            "sqlite://{}/committed.sqlite?mode=rwc&{options}",
            env!("CARGO_TARGET_TMPDIR")
        );
    }

    let (server, name) = address.rsplit_once('/').expect("a database name");

    format!("{server}/{name}_committed?{options}")
}

#[allow(dead_code, reason = "each test file takes the one it needs")]
pub fn app_on_a_database_of_its_own() -> Application {
    app_on(scratch_database_url())
}

/// As [`app_on_a_database_of_its_own`], where a SQLite connection gives up on a held write lock
/// after a tenth of a second instead of five seconds, so a test of that takes under a second.
#[allow(dead_code, reason = "each test file takes the one it needs")]
pub fn app_with_a_short_wait_for_the_write_lock() -> Application {
    let url = scratch_database_url();

    if url.starts_with("sqlite:") {
        app_on(format!("{url}&busy_timeout=100"))
    } else {
        app_on(url)
    }
}

fn app_on(url: String) -> Application {
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([("APP_ENV", "testing"), ("CACHE_STORE", "memory")])
        .with_env("DATABASE_URL", url)
        .create()
}
