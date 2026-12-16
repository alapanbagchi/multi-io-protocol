//! Shared command helpers and subcommand modules.

pub(crate) mod bench;
mod bench_worker;
pub(crate) mod capture;
mod cleanup;
pub(crate) mod events;
pub(crate) mod input;
pub(crate) mod inspect;
pub(crate) mod overlay;
pub(crate) mod stats;
mod theme;

use anyhow::{Context, Result};
use mio_client::{ClientConfig, MioClient};
use mio_proto::{Region, REGION_FLAG_PRIMARY, SHARED_DESKTOP_WORKSPACE_ID};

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

/// Resolves the shared-desktop workspace and a region suitable for pointer motion.
pub(crate) fn resolve_shared_region(client: &mut MioClient) -> Result<(u32, Region)> {
    let workspaces = client
        .list_workspaces()
        .context("failed to list workspaces")?;
    let workspace = workspaces
        .iter()
        .find(|w| w.workspace_id == SHARED_DESKTOP_WORKSPACE_ID)
        .or_else(|| workspaces.first())
        .ok_or_else(|| anyhow::anyhow!("daemon reported no workspaces"))?;
    let region = workspace
        .regions
        .iter()
        .find(|r| r.flags & REGION_FLAG_PRIMARY != 0)
        .or_else(|| workspace.regions.first())
        .ok_or_else(|| {
            anyhow::anyhow!(
                "workspace {} has no display regions",
                workspace.workspace_id
            )
        })?;
    Ok((workspace.workspace_id, region.clone()))
}
