use laravel::prelude::*;

use crate::http::handlers::{about, entries, entry_types};

pub fn routes(route: &mut Router) {
    route.get("/", about::show);
    route.get("/types", entry_types::index);
    route.get("/types/{type}", entry_types::show);
    route.get("/entries/{type}", entries::index);
    route.get("/entries/{type}/{id}", entries::show);

    route.fallback(async || laravel::abort(404));
}
