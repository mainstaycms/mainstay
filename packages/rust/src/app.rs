use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::http::middleware::SpoofMethods;

use crate::access::capability;
use crate::config::content::Content;
use crate::content;
use crate::content::paths::route::validate_for_locales;
use crate::http::api_errors;
use crate::http::middleware::require_signing_key::RequireSigningKey;
use crate::http::middleware::valid_path_encoding::refuse_malformed_path_encoding;
use crate::routes;

pub(crate) const API_PREFIX: &str = "/api/mainstay";
pub(crate) const HEALTH_PATH: &str = "/up";

/// The stack of every thread that serves: the deepest document taken is walked by recursion
/// (`content::unique_json::DEEPEST_DOCUMENT`), which a thread's default 2 MiB does not hold.
pub const THREAD_STACK_BYTES: usize = 16 * 1024 * 1024;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    // Declared in code, so an invalid type stops the app as it boots rather than on its first request...
    if let Err(problem) = capability::check_names_are_distinct(content::types()) {
        panic!("invalid content types: {problem}");
    }

    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_middleware(|middleware, config| {
            middleware.append(RequireSigningKey::new(&config.app));
            middleware.append(refuse_malformed_path_encoding);
            // For HTML forms, of which there are none, and it reads a form body before any handler.
            middleware.remove::<SpoofMethods>();
        })
        .with_errors(|errors, _| {
            errors.respond(api_errors::answer_in_json);
        })
        // The content locales are configuration, so what a route owes them is checked here: as the
        // app starts, commands included.
        .booted(|_| async {
            validate_for_locales(content::types(), &laravel::config().section::<Content>().locales)
                .map_err(|problem| laravel::Error::msg(format!("invalid content types: {problem}")))
        })
        .with_routing(|routing, _| {
            routing
                .routes(routes::media::routes)
                .api(routes::api::routes)
                .api_prefix(API_PREFIX)
                .health(HEALTH_PATH);
        })
}

pub fn create() -> Application {
    configure().create()
}
