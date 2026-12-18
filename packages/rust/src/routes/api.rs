use laravel::http::middleware::{LimitBody, LimitUploads};
use laravel::prelude::*;

use crate::mcp;

use crate::http::handlers::{about, draft_publications, drafts, entries, entry_types, globals, paths, schema};

pub fn routes(route: &mut Router) {
    route.get("/", about::show);
    route.get("/types", entry_types::index);
    route.get("/types/{type}", entry_types::show);
    route.get("/schema", schema::show);
    route.get("/path", paths::show);
    route.get("/entries/{type}", entries::index);
    // The handler bounds the body itself, once it knows the caller may write; the framework's own
    // limits would answer before that.
    route
        .post("/entries/{type}", entries::store)
        .middleware(LimitBody::none())
        .middleware(LimitUploads::none());
    route.get("/entries/{type}/{id}", entries::show);
    route
        .patch("/entries/{type}/{id}", entries::update)
        .middleware(LimitBody::none())
        .middleware(LimitUploads::none());
    // A delete reads no body, so none is refused for its size.
    route
        .delete("/entries/{type}/{id}", entries::destroy)
        .middleware(LimitBody::none())
        .middleware(LimitUploads::none());

    route.get("/globals/{type}", globals::show);
    // The handler bounds the body itself, once it knows the caller may write.
    route
        .put("/globals/{type}", globals::update)
        .middleware(LimitBody::none())
        .middleware(LimitUploads::none());

    route.get("/drafts", drafts::index);
    // As a create's: the handler bounds the body itself.
    route
        .post("/drafts", drafts::store)
        .middleware(LimitBody::none())
        .middleware(LimitUploads::none());
    route.get("/drafts/{id}", drafts::show);
    // Neither reads a body, so none is refused for its size.
    route
        .delete("/drafts/{id}", drafts::destroy)
        .middleware(LimitBody::none())
        .middleware(LimitUploads::none());
    route
        .post("/drafts/{id}/publish", draft_publications::store)
        .middleware(LimitBody::none())
        .middleware(LimitUploads::none());

    // The endpoint bounds the body itself, once it knows the caller is stored.
    route
        .post("/mcp", mcp::post)
        .middleware(LimitBody::none())
        .middleware(LimitUploads::none());

    route.fallback(async || laravel::abort(404));
}
