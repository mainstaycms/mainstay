//! The SDK's side: what `initialize` answers, the tool listing and the tool call, for the caller the
//! endpoint carried in with the request.

use std::borrow::Cow;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use laravel::axum::http::request::Parts;
use laravel::context::Context;
use rmcp::ServerHandler;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, ErrorData, Implementation, InitializeRequestParams, InitializeResult,
    ListToolsResult, PaginatedRequestParams, ProtocolVersion, ServerCapabilities,
};
use rmcp::service::{RequestContext, RoleServer};

use super::outcome::Outcome;
use super::tools::{self, Arguments};
use crate::access::caller::Caller;
use crate::config::content::Content;

/// The versions of the initialize family, newest first, which `initialize` answers with.
const INITIALIZE_VERSIONS: [ProtocolVersion; 2] = [ProtocolVersion::V_2025_11_25, ProtocolVersion::V_2025_06_18];
const SERVER_NAME: &str = "mainstay";

/// What the endpoint carries from the request to the SDK's handler: who called, the context the operations run in,
/// and the arguments of a tool call as they were sent.
#[derive(Clone)]
pub struct Carried {
    pub caller: Arc<Caller>,
    pub context: Context,
    pub arguments: Arc<Arguments>,
    /// Set by a call that was refused as a handle nobody is listed, whose answer must then carry the one request id.
    pub is_unlisted: Arc<AtomicBool>,
}

#[derive(Clone)]
pub struct Server;

impl Server {
    fn carried(context: &RequestContext<RoleServer>) -> Result<Carried, ErrorData> {
        context
            .extensions
            .get::<Parts>()
            .and_then(|parts| parts.extensions.get::<Carried>())
            .cloned()
            .ok_or_else(|| ErrorData::invalid_request("this request carries no caller", None))
    }
}

impl ServerHandler for Server {
    fn get_info(&self) -> InitializeResult {
        InitializeResult::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(SERVER_NAME, env!("CARGO_PKG_VERSION")))
    }

    fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
        Cow::Owned(vec![
            ProtocolVersion::V_2025_06_18,
            ProtocolVersion::V_2025_11_25,
            ProtocolVersion::V_2026_07_28,
        ])
    }

    /// Answers the version asked for where the initialize family has it, and the newest of it otherwise: the
    /// handshake belongs to that family alone.
    async fn initialize(
        &self,
        request: InitializeRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<InitializeResult, ErrorData> {
        let version = INITIALIZE_VERSIONS
            .iter()
            .find(|version| **version == request.protocol_version)
            .unwrap_or(&INITIALIZE_VERSIONS[0]);

        Ok(self.get_info().with_protocol_version(version.clone()))
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let carried = Self::carried(&context)?;

        Ok(ListToolsResult::with_all_items(tools::listing(&carried.caller)))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let carried = Self::carried(&context)?;
        let name = request.name.into_owned();
        let is_unlisted = carried.is_unlisted.clone();

        // The SDK runs this on a task of its own, which knows nothing of the request: the operations run in
        // the request's context, and a panic in one is a failed call.
        let outcome = carried
            .context
            .clone()
            .scope(async move {
                laravel::task::spawn(async move {
                    let locales = laravel::config().section::<Content>().locales.clone();

                    tools::call(&carried.caller, &name, &carried.arguments, &locales).await
                })
                .await
            })
            .await
            .unwrap_or_else(|error| {
                laravel::report(laravel::Error::msg(format!("a tool call failed: {error}")));

                Outcome::failed()
            });

        is_unlisted.store(matches!(outcome, Outcome::Unlisted(_)), Ordering::Relaxed);

        Ok(outcome.into_result().into())
    }
}
