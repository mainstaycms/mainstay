use laravel::config::database::{ConnectionConfig, Database};
use laravel::config::{self, Env};

/// One connection, whose driver is chosen by the scheme of `DATABASE_URL`: `postgres://`,
/// `mysql://`, `mariadb://` or `sqlite:`.
#[config::section]
fn database(env: &Env) -> Database {
    let mut database = Database {
        default: "default".to_owned(),
        ..Database::default()
    };

    database
        .add_connection(
            "default",
            ConnectionConfig::new("postgres://postgres@127.0.0.1/mainstay"),
        )
        .apply_env(env);

    database
}
