//! Shared command helpers and subcommand modules.

pub(crate) mod capture;
pub(crate) mod input;
pub(crate) mod inspect;

use anyhow::{Context, Result};
use mio_client::{ClientConfig, MioClient};

/// Connects to a MIO daemon endpoint and performs the protocol handshake.
pub(crate) fn connect(endpoint: &str, client_name: &str, auth_token: &str) -> Result<MioClient> {
    #[cfg(windows)]
    {
        let config = ClientConfig {
            endpoint: endpoint.to_owned(),
            client_name: client_name.to_owned(),
            auth_token: auth_token.as_bytes().to_vec(),
            ..ClientConfig::default()
        };
        MioClient::connect(config)
            .with_context(|| format!("failed to connect to MIO daemon at {endpoint}"))
    }
    #[cfg(not(windows))]
    {
        anyhow::bail!(
            "cannot connect to {endpoint} as {client_name}: Named Pipe IPC requires Windows"
        )
    }
}
