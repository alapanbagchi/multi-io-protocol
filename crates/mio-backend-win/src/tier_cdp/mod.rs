//! Thin synchronous bridge over `mio-bridge-cdp` for Tier 2 browser/Electron input.

#![cfg(windows)]

mod convert;
use std::collections::HashMap;
use std::fmt;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use mio_bridge_cdp::{CdpClient, DispatchKeyEventParams, DispatchMouseEventParams};
use mio_core::BackendError;
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};

pub(crate) use convert::{
    key_event_params, mouse_button_event, mouse_moved, mouse_wheel_event, touch_event,
};
const COMMAND_TIMEOUT_MS: u64 = 2_000;
const REPLY_TIMEOUT_MS: u64 = 3_500;
/// One prepared CDP input action for a target WebSocket endpoint.
#[derive(Debug, Clone)]
pub(crate) enum CdpAction {
    Mouse(DispatchMouseEventParams),
    Key(DispatchKeyEventParams),
    Text(String),
}
enum CdpCommand {
    Execute {
        url: String,
        actions: Vec<CdpAction>,
        reply: Sender<Result<(), String>>,
    },
    Shutdown,
}
/// Cached CDP connections owned by a dedicated Tokio worker thread.
pub(crate) struct CdpRouter {
    tx: UnboundedSender<CdpCommand>,
    join: Option<JoinHandle<()>>,
}
impl fmt::Debug for CdpRouter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CdpRouter").finish_non_exhaustive()
    }
}
impl CdpRouter {
    /// Spawns the CDP worker thread and its Tokio runtime.
    pub(crate) fn new() -> Result<Self, BackendError> {
        let (tx, rx) = unbounded_channel::<CdpCommand>();
        let (init_tx, init_rx) = mpsc::sync_channel::<Result<(), BackendError>>(1);
        let join = thread::Builder::new()
            .name("mio-cdp-worker".to_owned())
            .spawn(move || worker_main(rx, init_tx))
            .map_err(|err| BackendError::Fault(format!("spawn CDP worker failed: {err}")))?;

        match init_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => Ok(Self {
                tx,
                join: Some(join),
            }),
            Ok(Err(err)) => Err(err),
            Err(err) => Err(BackendError::Fault(format!(
                "CDP worker failed to initialize: {err}"
            ))),
        }
    }

    /// Executes a batch of CDP actions for one endpoint, connecting lazily.
    pub(crate) fn execute(&self, url: &str, actions: Vec<CdpAction>) -> Result<(), BackendError> {
        if actions.is_empty() {
            return Ok(());
        }
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .send(CdpCommand::Execute {
                url: url.to_owned(),
                actions,
                reply: reply_tx,
            })
            .map_err(|_| BackendError::Fault("CDP worker is not running".to_owned()))?;
        match reply_rx.recv_timeout(Duration::from_millis(REPLY_TIMEOUT_MS)) {
            Ok(Ok(())) => Ok(()),
            Ok(Err(message)) => Err(BackendError::Fault(message)),
            Err(_) => Err(BackendError::Fault(
                "CDP command timed out waiting for worker".to_owned(),
            )),
        }
    }
}
impl Drop for CdpRouter {
    fn drop(&mut self) {
        let _ = self.tx.send(CdpCommand::Shutdown);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}
fn worker_main(
    mut rx: tokio::sync::mpsc::UnboundedReceiver<CdpCommand>,
    init_tx: mpsc::SyncSender<Result<(), BackendError>>,
) {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(err) => {
            let _ = init_tx.send(Err(BackendError::Fault(format!(
                "failed to build CDP runtime: {err}"
            ))));
            return;
        }
    };
    let _ = init_tx.send(Ok(()));

    runtime.block_on(async move {
        let mut clients: HashMap<String, CdpClient> = HashMap::new();
        while let Some(command) = rx.recv().await {
            match command {
                CdpCommand::Execute {
                    url,
                    actions,
                    reply,
                } => {
                    let result = execute_actions(&mut clients, &url, actions).await;
                    let _ = reply.send(result);
                }
                CdpCommand::Shutdown => {
                    for (_, client) in clients.drain() {
                        let _ = client.close().await;
                    }
                    break;
                }
            }
        }
    });
}

async fn execute_actions(
    clients: &mut HashMap<String, CdpClient>,
    url: &str,
    actions: Vec<CdpAction>,
) -> Result<(), String> {
    let stale = clients.get(url).is_none_or(CdpClient::is_closed);
    if stale {
        if let Some(old) = clients.remove(url) {
            let _ = old.close().await;
        }
        let client =
            CdpClient::connect_with_timeout(url, Duration::from_millis(COMMAND_TIMEOUT_MS))
                .await
                .map_err(|err| err.to_string())?;
        clients.insert(url.to_owned(), client);
    }

    let mut failure = None;
    if let Some(client) = clients.get(url) {
        for action in actions {
            let result = match action {
                CdpAction::Mouse(params) => client
                    .dispatch_mouse_event(params)
                    .await
                    .map_err(|err| err.to_string()),
                CdpAction::Key(params) => client
                    .dispatch_key_event(params)
                    .await
                    .map_err(|err| err.to_string()),
                CdpAction::Text(text) => client
                    .insert_text(&text)
                    .await
                    .map_err(|err| err.to_string()),
            };
            if let Err(err) = result {
                failure = Some(err);
                break;
            }
        }
    } else {
        failure = Some("CDP client disappeared after connect".to_owned());
    }

    if let Some(err) = failure {
        if let Some(client) = clients.remove(url) {
            let _ = client.close().await;
        }
        return Err(err);
    }
    Ok(())
}
