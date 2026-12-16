pub mod error;
pub mod mcp_bridge;
pub mod mcp_protocol;
pub mod mcp_stdio;
pub mod routes_jobs;
pub mod routes_misc;
pub mod server;

pub const CRATE_NAME: &str = "t2a-server";

pub fn crate_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub use error::ApiError;
pub use mcp_bridge::{
    compute_role_proof, BridgeCommandRequest, BridgeCommandResponse, BridgePermission, BridgeRole,
    McpBridge, PairRequest, PairResponse, PairingChallenge,
};
pub use mcp_stdio::{handle_rpc_request, run_mcp_stdio, run_mcp_stdio_io};
pub use server::{build_router, serve, start_server, AppState, RunningServer, ServerConfig};
