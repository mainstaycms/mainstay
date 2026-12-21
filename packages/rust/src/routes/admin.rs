//! The admin's identity routes, in the `web` group: a session, cookies and the form token. Everything else under
//! the admin prefix is for an account signed in, and a guest is sent to sign in.

use laravel::http::middleware::LimitBody;
use laravel::prelude::*;

use crate::http::handlers::{
    account, dashboard, invitations, not_found, password_reset_links, password_resets, sessions, settings,
};
use crate::http::middleware::admin_session::require_signed_in;
use crate::identity::ADMIN_PREFIX;

pub const LOGIN_PATH: &str = "/admin/login";
pub const FORGOT_PASSWORD_PATH: &str = "/admin/forgot-password";
/// A password is as long as the body that carries it, so this is the longest.
const MOST_BODY_MEGABYTES: usize = 1;

/// Every path above that takes some of `GET` and `POST` only.
const SCREEN_AND_FORM_PATHS: [&str; 8] = [
    "/login",
    "/logout",
    "/forgot-password",
    "/reset-password",
    "/reset-password/{token}",
    "/account",
    "/settings",
    "/users/{id}/invite",
];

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
                route.get("/account", account::show);
                route.post("/account", account::update);
                route.get("/settings", settings::show);
                route.post("/settings", settings::store);
                route.post("/users/{id}/invite", invitations::store);
                // A page of its own that a guest may not tell from any other path of the admin: these only
                // take a `POST`, and a browser that follows a link to one is sent to sign in, or told it is not there.
                route.get("/logout", not_found::show);
                route.get("/reset-password", not_found::show);
                route.get("/users/{id}/invite", not_found::show);
                // A method no screen of the path takes is the not-found as well, never a 405 that names the
                // methods a screen takes.
                for path in SCREEN_AND_FORM_PATHS {
                    route.put(path, not_found::show);
                    route.patch(path, not_found::show);
                    route.delete(path, not_found::show);
                }
                route.fallback(not_found::show);
            });
        });
}
