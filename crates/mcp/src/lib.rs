//! The MCP server and its tools, which see the workspace only as an agent may.

mod http;
mod tools;

pub use http::{Server, StartError};
