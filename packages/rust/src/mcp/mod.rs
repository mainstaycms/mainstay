//! The MCP endpoint, `POST /mcp`: the content API as fourteen tools over JSON-RPC, on the official SDK
//! (`rmcp`), stateless and answering in JSON. A tool calls the operation its REST route calls
//! (`operations`), so it can give a caller nothing its route would not.

mod endpoint;
mod envelope;
mod outcome;
mod server;
mod tools;

pub use endpoint::post;
