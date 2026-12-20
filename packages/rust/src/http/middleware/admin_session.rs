use laravel::auth::Auth;
use laravel::http::{Next, Redirect, Request, Response, middleware};

use crate::identity::ADMIN_PREFIX;
use crate::identity::user::User;
use crate::routes::admin::LOGIN_PATH;

/// The session key of the admin address a guest asked for, kept so that signing in goes back to it.
pub const INTENDED: &str = "mainstay.intended";

/// What a guest's address may add to the session, in bytes: a longer one is not kept, and sign-in goes to the admin's
/// root.
const LONGEST_ADDRESS: usize = 2048;

/// Sends a guest to the sign-in page, remembering the admin address a `GET` asked for: path and query only, so
/// signing in can only ever lead back into the admin.
#[middleware]
pub async fn require_signed_in(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    if auth.check().await? {
        return Ok(next.run(request).await);
    }

    if *request.method() == laravel::http::Method::GET
        && let Some(address) = request.uri().path_and_query().map(|address| address.as_str())
        && address.len() <= LONGEST_ADDRESS
    {
        request.session()?.put(INTENDED, address);
    }

    Ok(Response::new(Redirect::to(LOGIN_PATH)))
}

/// The remembered address if it is inside the admin, whatever the session held.
pub fn is_inside_admin(address: &str) -> bool {
    let Some(rest) = address.strip_prefix(ADMIN_PREFIX) else {
        return false;
    };

    matches!(rest.chars().next(), None | Some('/' | '?'))
        && !rest.starts_with("//")
        && !address.contains(['\\', '\r', '\n'])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_addresses_inside_the_admin_are_gone_back_to() {
        for good in [
            "/admin",
            "/admin/",
            "/admin?x=1",
            "/admin/nothing-here?tab=2",
            "/admin/users/1",
        ] {
            assert!(is_inside_admin(good), "{good}");
        }
        for bad in [
            "",
            "/",
            "//evil.example",
            "/administrator",
            "/admin//evil.example",
            "https://evil.example/admin",
            "/admin\\evil",
            "/adminx",
            "admin",
        ] {
            assert!(!is_inside_admin(bad), "{bad}");
        }
    }
}
