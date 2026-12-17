#![forbid(unsafe_code)]
//! Native Rust Model Context Protocol (MCP) stdio server for MIO.

use std::io::{self, BufReader, BufWriter};

use clap::Parser;
use mio_mcp::transport::DEFAULT_MCP_HEARTBEAT_MS;
use mio_mcp::{run_stdio, McpConfig, McpServer};
use mio_proto::DEFAULT_WINDOWS_PIPE;

#[derive(Debug, Parser)]
#[command(name = "mio-mcp", about = "MCP stdio server for MIO")]
struct Args {
    /// MIO daemon named-pipe endpoint.
    #[arg(long, default_value = DEFAULT_WINDOWS_PIPE)]
    endpoint: String,
    /// Client name sent in the MIO Hello handshake.
    #[arg(long, default_value = "mio-mcp")]
    client_name: String,
    /// Optional authentication token sent in the MIO Hello handshake.
    #[arg(long, env = "MIO_AUTH_TOKEN", default_value = "")]
    auth_token: String,
    /// Heartbeat interval in milliseconds negotiated in Hello (3x idle timeout).
    #[arg(long, default_value_t = DEFAULT_MCP_HEARTBEAT_MS)]
    heartbeat_ms: u32,
    /// Tracing log level (or RUST_LOG filter).
    #[arg(long, default_value = "info")]
    log_level: String,
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(&args.log_level));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(io::stderr)
        .init();

    let mut server = McpServer::new(McpConfig {
        endpoint: args.endpoint,
        client_name: args.client_name,
        auth_token: args.auth_token,
        heartbeat_ms: args.heartbeat_ms,
    });
    let stdin = io::stdin();
    let stdout = io::stdout();
    let reader = BufReader::new(stdin.lock());
    let writer = BufWriter::new(stdout.lock());
    run_stdio(&mut server, reader, writer)
}
