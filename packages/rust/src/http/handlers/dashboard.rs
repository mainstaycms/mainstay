use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::view::View;
use serde::Serialize;

use crate::admin::frame::{Crumb, Frame};
use crate::identity::user::User;

#[derive(Serialize)]
struct Dashboard {
    frame: Frame,
}

/// The frame, Dashboard current; its widgets are a later slice's.
pub async fn show(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<View> {
    let frame = Frame::of(&user, Some(request.path()), None, vec![Crumb::here("Dashboard")]).await?;

    Ok(view("admin.dashboard", Dashboard { frame }))
}
