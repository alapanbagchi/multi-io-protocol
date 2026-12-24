//! Single-owner Tokio event loop driving `mio_core::Broker`.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use mio_backend_win::HumanWatcherEvent;
use mio_core::Broker;
use mio_overlay::{OverlayRenderer, OverlayStateStore};
use mio_proto::{Region, ShmInputRecord};
use parking_lot::RwLock;
use tokio::sync::{mpsc, watch};
use tokio::time::{interval, MissedTickBehavior};

use crate::audit_sink::AuditFileSink;
use crate::runtime_commands::BrokerCommand;
use crate::runtime_state::BrokerEventLoop;
use crate::tray::{SystemTray, TrayCommand};

/// Inputs required to start the single-owner broker event loop.
pub(crate) struct BrokerLoopArgs {
    pub(crate) broker: Broker,
    pub(crate) regions: Arc<RwLock<Vec<Region>>>,
    pub(crate) overlay_store: Arc<OverlayStateStore>,
    pub(crate) overlay_renderer: Arc<dyn OverlayRenderer>,
    pub(crate) drain_shm: Arc<dyn Fn() -> Vec<(u32, ShmInputRecord)> + Send + Sync>,
    pub(crate) shm_wake_rx: mpsc::UnboundedReceiver<()>,
    pub(crate) commands: mpsc::UnboundedReceiver<BrokerCommand>,
    pub(crate) human_rx: mpsc::UnboundedReceiver<HumanWatcherEvent>,
    pub(crate) human_keepalive: mpsc::UnboundedSender<HumanWatcherEvent>,
    pub(crate) tray: Option<SystemTray>,
    pub(crate) tray_rx: Option<mpsc::UnboundedReceiver<TrayCommand>>,
    pub(crate) audit_sink: Option<AuditFileSink>,
    pub(crate) shutdown: watch::Receiver<bool>,
    pub(crate) shutdown_tx: watch::Sender<bool>,
}

impl fmt::Debug for BrokerLoopArgs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BrokerLoopArgs")
            .field("tray", &self.tray.is_some())
            .field("audit_sink", &self.audit_sink)
            .finish_non_exhaustive()
    }
}

async fn recv_tray(rx: &mut Option<mpsc::UnboundedReceiver<TrayCommand>>) -> TrayCommand {
    if let Some(channel) = rx {
        if let Some(command) = channel.recv().await {
            return command;
        }
    }
    std::future::pending().await
}

/// Runs the broker event loop until shutdown, then unwinds every session.
pub(crate) async fn run_broker_loop(args: BrokerLoopArgs) -> anyhow::Result<()> {
    let BrokerLoopArgs {
        broker,
        regions,
        overlay_store,
        overlay_renderer,
        drain_shm,
        mut shm_wake_rx,
        mut commands,
        mut human_rx,
        human_keepalive: _human_keepalive,
        tray,
        mut tray_rx,
        audit_sink,
        mut shutdown,
        shutdown_tx,
    } = args;
    let mut event_loop = BrokerEventLoop::new(
        broker,
        regions,
        overlay_store,
        overlay_renderer,
        drain_shm,
        audit_sink,
        tray,
    );
    let mut ticker = interval(Duration::from_millis(250));
    ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);
    ticker.tick().await;

    loop {
        tokio::select! {
            biased;
            _ = shutdown.changed() => break,
            Some(()) = shm_wake_rx.recv() => {
                while shm_wake_rx.try_recv().is_ok() {}
                event_loop.drain_shm();
            }
            command = commands.recv() => match command {
                Some(command) => event_loop.handle_command(command),
                None => break,
            },
            event = human_rx.recv() => {
                if let Some(event) = event {
                    event_loop.handle_human(event);
                }
            }
            command = recv_tray(&mut tray_rx) => {
                if event_loop.handle_tray(command) {
                    let _ = shutdown_tx.send(true);
                    break;
                }
            }
            _ = ticker.tick() => event_loop.handle_tick(),
        }
    }
    event_loop.shutdown();
    Ok(())
}
