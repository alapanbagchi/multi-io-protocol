//! Windows daemon bootstrap wiring backend, overlay, broker, tray, and pipe.

use std::sync::Arc;

use anyhow::{Context, Result};
use mio_backend_win::{HumanWatcher, HumanWatcherEvent, WindowsBackend, WindowsBackendConfig};
use mio_core::{
    ArbitratorConfig, Broker, BrokerConfig, OverlaySink, PlatformBackend, PolicyConfig,
    RateLimitConfig,
};
use mio_overlay::{
    CursorTheme, NullOverlayRenderer, OverlayRenderer, OverlayStateStore, WindowsOverlayRenderer,
};
use mio_proto::ShmInputRecord;
use parking_lot::RwLock;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::audit_sink::AuditFileSink;
use crate::config::{self, EffectiveConfig};
use crate::overlay_bridge::OverlayStoreSink;
use crate::runtime::{self, BrokerLoopArgs};
use crate::server;
use crate::tray::SystemTray;
use crate::DaemonArgs;

/// Handle to a running daemon accept loop and broker event loop.
#[derive(Debug)]
pub struct DaemonHandle {
    shutdown_tx: watch::Sender<bool>,
    shutdown_rx: watch::Receiver<bool>,
    accept_task: JoinHandle<Result<()>>,
    runtime_task: JoinHandle<Result<()>>,
    watcher: Option<HumanWatcher>,
}

impl DaemonHandle {
    /// Waits until a tray or external shutdown signal is observed.
    pub async fn wait_for_shutdown(&self) {
        let mut rx = self.shutdown_rx.clone();
        if *rx.borrow() {
            return;
        }
        let _ = rx.changed().await;
    }

    /// Signals shutdown, then waits for all pipe and broker tasks to unwind.
    pub async fn shutdown(self) -> Result<()> {
        let DaemonHandle {
            shutdown_tx,
            shutdown_rx: _,
            accept_task,
            runtime_task,
            watcher,
        } = self;
        let _ = shutdown_tx.send(true);
        drop(watcher);
        let (accept_res, runtime_res) = tokio::join!(accept_task, runtime_task);
        accept_res.context("daemon accept task panicked")??;
        runtime_res.context("daemon runtime task panicked")??;
        Ok(())
    }
}

/// Starts the daemon and returns a handle once the pipe is listening.
pub async fn run_daemon(args: DaemonArgs) -> Result<DaemonHandle> {
    let _ = mio_backend_win::enable_per_monitor_dpi_awareness();
    let effective = config::resolve(&args)?;
    let default_theme = resolve_cursor_theme(&args, &effective.cursor_theme)?;
    let store = Arc::new(OverlayStateStore::new());
    store.set_default_theme(default_theme);
    let renderer: Box<dyn OverlayRenderer> = if args.no_overlay {
        Box::new(NullOverlayRenderer::new())
    } else {
        Box::new(WindowsOverlayRenderer::new(Arc::clone(&store)))
    };
    let mut renderer = renderer;
    renderer
        .start()
        .context("failed to start overlay renderer")?;
    let renderer: Arc<dyn OverlayRenderer> = Arc::from(renderer);
    let regions = Arc::new(RwLock::new(mio_backend_win::enumerate_regions()));
    let overlay_sink: Arc<dyn OverlaySink> = Arc::new(OverlayStoreSink::new(
        Arc::clone(&store),
        Arc::clone(&renderer),
        Arc::clone(&regions),
    ));

    let backend = Arc::new(
        WindowsBackend::new(WindowsBackendConfig {
            human_idle_threshold_ms: effective.idle_threshold_ms,
            uia_timeout_ms: effective.uia_timeout_ms,
            capture_exclude_supported: true,
        })
        .context("failed to initialize Windows backend")?,
    );
    let broker_config = build_broker_config(&effective);
    let broker = Broker::new(
        broker_config,
        Arc::clone(&backend) as Arc<dyn PlatformBackend>,
        overlay_sink,
    );
    let drain_backend = Arc::clone(&backend);
    let drain_shm: Arc<dyn Fn() -> Vec<(u32, ShmInputRecord)> + Send + Sync> =
        Arc::new(move || drain_backend.drain_shm_records());
    let (shm_wake_tx, shm_wake_rx) = mpsc::unbounded_channel::<()>();
    backend.set_shm_wake_sender(shm_wake_tx);

    let (human_tx, human_rx) = mpsc::unbounded_channel::<HumanWatcherEvent>();
    let watcher = if args.no_human_watcher {
        None
    } else {
        Some(
            HumanWatcher::start(backend.last_human_input_ns(), human_tx.clone())
                .context("failed to start human input watcher")?,
        )
    };
    let (tray, tray_rx) = if effective.no_tray {
        (None, None)
    } else {
        match SystemTray::spawn() {
            Ok((tray, rx)) => (Some(tray), Some(rx)),
            Err(err) => {
                tracing::warn!(error = %err, "failed to start system tray");
                (None, None)
            }
        }
    };
    let audit_sink = effective
        .audit_log_path
        .as_ref()
        .map(|path| AuditFileSink::new(path.clone()));

    let (command_tx, command_rx) = mpsc::unbounded_channel();
    let (shutdown_tx, runtime_shutdown) = watch::channel(false);
    let shutdown_rx = shutdown_tx.subscribe();
    let loop_args = BrokerLoopArgs {
        broker,
        regions,
        overlay_store: Arc::clone(&store),
        overlay_renderer: Arc::clone(&renderer),
        drain_shm,
        shm_wake_rx,
        commands: command_rx,
        human_rx,
        human_keepalive: human_tx,
        tray,
        tray_rx,
        audit_sink,
        shutdown: runtime_shutdown,
        shutdown_tx: shutdown_tx.clone(),
    };
    let runtime_task = tokio::spawn(runtime::run_broker_loop(loop_args));
    let accept_shutdown = shutdown_tx.subscribe();
    let accept_task = match server::spawn_server(args.pipe, command_tx, accept_shutdown) {
        Ok(task) => task,
        Err(err) => {
            let _ = shutdown_tx.send(true);
            runtime_task.abort();
            return Err(err);
        }
    };
    Ok(DaemonHandle {
        shutdown_tx,
        shutdown_rx,
        accept_task,
        runtime_task,
        watcher,
    })
}

fn build_broker_config(effective: &EffectiveConfig) -> BrokerConfig {
    let defaults = RateLimitConfig::default();
    BrokerConfig {
        daemon_version: env!("CARGO_PKG_VERSION").to_owned(),
        policy: PolicyConfig {
            user_denylist: effective.user_denylist.clone(),
            user_allowlist: effective.user_allowlist.clone(),
            ..PolicyConfig::default()
        },
        arbitrator: ArbitratorConfig {
            human_idle_threshold_ms: effective.idle_threshold_ms,
            ..ArbitratorConfig::default()
        },
        rate_limit: RateLimitConfig {
            pointer_frames_per_sec: effective
                .max_pointer_fps
                .unwrap_or(defaults.pointer_frames_per_sec),
            key_events_per_sec: effective.max_key_eps.unwrap_or(defaults.key_events_per_sec),
        },
        privacy_redact: effective.privacy_redact,
        expected_auth_token: effective.auth_token.clone(),
        ..BrokerConfig::default()
    }
}

fn resolve_cursor_theme(args: &DaemonArgs, theme_spec: &str) -> Result<CursorTheme> {
    match &args.cursor_theme_file {
        Some(path) => CursorTheme::from_file(path)
            .with_context(|| format!("failed to load cursor theme from {}", path.display())),
        None => CursorTheme::parse_spec(theme_spec)
            .with_context(|| format!("invalid cursor theme '{theme_spec}'")),
    }
}
