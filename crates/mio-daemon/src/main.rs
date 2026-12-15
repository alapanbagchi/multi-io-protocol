#![deny(unsafe_code)]
//! Binary entrypoint for `mio-daemon`.

use clap::Parser;
use mio_daemon::{run_daemon, DaemonArgs};
use tracing_subscriber::EnvFilter;

fn main() -> anyhow::Result<()> {
    #[cfg(windows)]
    let _ = mio_backend_win::enable_per_monitor_dpi_awareness();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(run_daemon_cli())
}

async fn run_daemon_cli() -> anyhow::Result<()> {
    let args = DaemonArgs::parse();
    init_tracing(&args.log_level);
    let handle = run_daemon(args).await?;
    tokio::select! {
        result = tokio::signal::ctrl_c() => result?,
        _ = handle.wait_for_shutdown() => {},
    }
    tracing::info!("shutdown requested; unwinding sessions");
    handle.shutdown().await?;
    Ok(())
}

/// Installs stderr tracing with `RUST_LOG` override or the CLI log level.
fn init_tracing(log_level: &str) {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(log_level));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_target(false)
        .try_init();
}
