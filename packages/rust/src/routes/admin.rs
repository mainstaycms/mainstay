//! The admin's identity routes, in the `web` group: a session, cookies and the form token. Everything else under
//! the admin prefix is for an account signed in, and a guest is sent to sign in.

use laravel::http::middleware::LimitBody;
use laravel::prelude::*;

use crate::http::handlers::{dashboard, invitations, password_reset_links, password_resets, sessions};
use crate::http::middleware::admin_session::require_signed_in;
use crate::identity::ADMIN_PREFIX;

pub const LOGIN_PATH: &str = "/admin/login";
pub const FORGOT_PASSWORD_PATH: &str = "/admin/forgot-password";
/// A password is as long as the body that carries it, so this is the longest.
const MOST_BODY_MEGABYTES: usize = 1;

pub fn routes(route: &mut Router) {
    route
        .prefix(ADMIN_PREFIX)
        .middleware(LimitBody::megabytes(MOST_BODY_MEGABYTES))
        .group(|route| {
            route.get("/login", sessions::create);
            route.post("/login", sessions::store);
            route.post("/logout", sessions::destroy);
            route.get("/forgot-password", password_reset_links::create);
            route.post("/forgot-password", password_reset_links::store);
            route.get("/reset-password/{token}", password_resets::create);
            route.post("/reset-password", password_resets::store);

            route.middleware(require_signed_in).group(|route| {
                route.get("/", dashboard::show);
                route.post("/users/{id}/invite", invitations::store);
                // A page of its own that a guest may not tell from any other path of the admin: these only
                // take a `POST`, and a browser that follows a link to one is sent to sign in, or told it is not there.
                route.get("/logout", async || laravel::abort(404));
                route.get("/reset-password", async || laravel::abort(404));
                route.get("/users/{id}/invite", async || laravel::abort(404));
                route.fallback(async || laravel::abort(404));
            });
        });
}
