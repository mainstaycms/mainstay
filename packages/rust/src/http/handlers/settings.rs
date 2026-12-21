//! The settings screen. Every setting is a plugin's and the app has no plugin with one, so the form holds none and a
//! post writes nothing.

use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::view::View;
use serde::Serialize;

use super::not_found;
use crate::access::holdings;
use crate::admin::frame::{Crumb, Frame};
use crate::identity::ADMIN_PREFIX;
use crate::identity::user::User;

const SAVED: &str = "Settings saved.";
const TITLE: &str = "General";

#[derive(Serialize)]
struct Settings {
    frame: Frame,
}

pub async fn show(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<View> {
    if !may_manage(&user).await? {
        return not_found::drawn(&user).await;
    }
    let breadcrumb = vec![Crumb::to("Settings", "/settings"), Crumb::here(TITLE)];
    let frame = Frame::of(&user, Some(request.path()), Some(TITLE), breadcrumb).await?;

    Ok(view("admin.settings", Settings { frame }))
}

pub async fn store(Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    if !may_manage(&user).await? {
        return Ok(not_found::drawn(&user).await?.into_response());
    }

    Ok(Redirect::to(format!("{ADMIN_PREFIX}/settings"))
        .with("status", SAVED)
        .into_response())
}

async fn may_manage(user: &User) -> laravel::Result<bool> {
    Ok(holdings::of(user.id)
        .await?
        .is_some_and(|account| account.may_manage_settings()))
}
