pub mod error;
pub mod routes_jobs;
pub mod routes_misc;
pub mod server;

pub const CRATE_NAME: &str = "t2a-server";

pub fn crate_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub use error::ApiError;
pub use server::{build_router, serve, start_server, AppState, RunningServer, ServerConfig};
