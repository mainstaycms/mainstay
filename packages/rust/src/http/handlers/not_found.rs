//! The admin's not-found: any path under the admin that answers no screen for the account, and any screen it may not
//! open, drawn alike so nothing on it tells a screen that is there from one that is not.

use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::view::View;
use serde::Serialize;

use crate::admin::frame::{Crumb, Frame};
use crate::identity::user::User;

const NOT_FOUND: &str = "Not found";

#[derive(Serialize)]
struct Missing {
    frame: Frame,
}

pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<View> {
    drawn(&user).await
}

pub async fn drawn(user: &User) -> laravel::Result<View> {
    let frame = Frame::of(user, None, Some(NOT_FOUND), vec![Crumb::here(NOT_FOUND)]).await?;

    Ok(view("admin.missing", Missing { frame }).with_status(404))
}
