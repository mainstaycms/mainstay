//! What each route does once its input is read: the one place an entry, a global, a draft or a type is
//! read or written through the API. The REST handlers (`http::handlers`) and the MCP tools (`mcp::tools`)
//! both call these, so a tool can never hand a caller more than its route does.

pub mod drafts;
pub mod entries;
pub mod entry_types;
pub mod globals;
pub mod paths;
