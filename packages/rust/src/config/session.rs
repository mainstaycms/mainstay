use laravel::config::session::{Driver, Session};
use laravel::config::{self, Env};

/// The admin's cookie, apart from any session of the host's site.
const COOKIE: &str = "mainstay_session";

/// Sessions are kept on the server, so one that is ended stays ended; the framework's default, the cookie, would
/// leave a copy of an old one worth what it was.
#[config::section]
fn session(env: &Env) -> Session {
    let mut session = Session::from_env(env);

    if env.get::<String>("SESSION_DRIVER").is_none() {
        session.driver = Driver::Database;
    }

    if env.get::<String>("SESSION_COOKIE").is_none() {
        session.cookie = COOKIE.to_owned();
    }

    session
}
