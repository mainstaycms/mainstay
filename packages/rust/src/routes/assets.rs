//! The admin's shared build, outside the `web` group: no session or cookie is read or set, whoever asks.

use laravel::prelude::*;

use crate::admin::assets::{self, PREFIX};

pub fn routes(route: &mut Router) {
    route.get(&format!("{PREFIX}/{{file}}"), assets::show);
}
