use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::view::View;

use crate::identity::ADMIN_PREFIX;
use crate::identity::user::User;

/// The admin's screens come in later slices; this page names the account and offers to sign it out.
pub async fn show(Authenticated(user): Authenticated<User>) -> View {
    view(
        "admin.dashboard",
        data! { name => user.name, admin_path => ADMIN_PREFIX },
    )
}
