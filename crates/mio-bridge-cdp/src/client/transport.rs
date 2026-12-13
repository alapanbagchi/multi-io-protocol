//! WebSocket background IO loops and pending response routing.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::timeout as tokio_timeout;
use tokio_tungstenite::tungstenite::Error as WsError;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};
use tracing::{debug, warn};

use crate::error::CdpError;
use crate::protocol::CdpResponse;

type WsStream = WebSocketStream<MaybeTlsStream<TcpStream>>;
type PendingSender = oneshot::Sender<Result<CdpResponse, CdpError>>;
type PendingMap = Mutex<HashMap<u64, PendingSender>>;
type CloseHandles = Mutex<Option<(JoinHandle<()>, JoinHandle<()>)>>;

/// Owns the background reader/writer tasks and pending request map.
pub(super) struct TransportIo {
    pending: Arc<PendingMap>,
    outbound: mpsc::UnboundedSender<Message>,
    closed: Arc<AtomicBool>,
    handles: CloseHandles,
}

/// Connects the WebSocket and starts its background reader and writer tasks.
pub(super) async fn connect(ws_url: &str) -> Result<TransportIo, CdpError> {
    let (ws_stream, _response): (WsStream, _) =
        connect_async(ws_url).await.map_err(map_connect_error)?;
    let (sink, stream) = ws_stream.split();

    let pending: Arc<PendingMap> = Arc::new(Mutex::new(HashMap::new()));
    let closed = Arc::new(AtomicBool::new(false));
    let reader = spawn_reader(stream, Arc::clone(&pending), Arc::clone(&closed));
    let (outbound, outbound_rx) = mpsc::unbounded_channel::<Message>();
    let writer = spawn_writer(sink, outbound_rx, Arc::clone(&closed));

    Ok(TransportIo {
        pending,
        outbound,
        closed,
        handles: Mutex::new(Some((writer, reader))),
    })
}

fn spawn_reader(
    mut stream: SplitStream<WsStream>,
    pending: Arc<PendingMap>,
    closed: Arc<AtomicBool>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        while let Some(item) = stream.next().await {
            match item {
                Ok(Message::Text(text)) => {
                    match serde_json::from_str::<CdpResponse>(text.as_str()) {
                        Ok(response) => dispatch_response(&pending, response),
                        Err(err) => warn!(error = %err, "ignoring malformed CDP JSON response"),
                    }
                }
                Ok(Message::Binary(binary)) => {
                    let parsed = std::str::from_utf8(binary.as_ref())
                        .ok()
                        .and_then(|text| serde_json::from_str::<CdpResponse>(text).ok());
                    match parsed {
                        Some(response) => dispatch_response(&pending, response),
                        None => warn!("ignoring non-JSON CDP binary frame"),
                    }
                }
                Ok(Message::Ping(_)) | Ok(Message::Pong(_)) | Ok(Message::Frame(_)) => {}
                Ok(Message::Close(_)) => {
                    debug!("CDP WebSocket closed by remote peer");
                    break;
                }
                Err(err) => {
                    warn!(error = %err, "CDP WebSocket read error");
                    break;
                }
            }
        }
        closed.store(true, Ordering::Release);
        fail_pending(&pending);
    })
}

fn spawn_writer(
    mut sink: SplitSink<WsStream, Message>,
    mut outbound_rx: mpsc::UnboundedReceiver<Message>,
    closed: Arc<AtomicBool>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        while let Some(message) = outbound_rx.recv().await {
            let is_close = matches!(message, Message::Close(_));
            if let Err(err) = sink.send(message).await {
                warn!(error = %err, "CDP WebSocket write error");
                closed.store(true, Ordering::Release);
                break;
            }
            if is_close {
                break;
            }
        }
        let _ = sink.close().await;
    })
}

impl TransportIo {
    pub(super) fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    pub(super) async fn send_request(
        &self,
        id: u64,
        payload: String,
        timeout: Duration,
    ) -> Result<CdpResponse, CdpError> {
        let (sender, receiver) = oneshot::channel();
        lock_pending(&self.pending).insert(id, sender);

        if self.outbound.send(Message::Text(payload.into())).is_err() {
            remove_pending(&self.pending, id);
            return Err(CdpError::Closed);
        }

        match tokio_timeout(timeout, receiver).await {
            Ok(Ok(Ok(response))) => Ok(response),
            Ok(Ok(Err(err))) => Err(err),
            Ok(Err(_)) => {
                remove_pending(&self.pending, id);
                Err(CdpError::Closed)
            }
            Err(_) => {
                remove_pending(&self.pending, id);
                Err(CdpError::Timeout)
            }
        }
    }

    pub(super) async fn close(&self, timeout: Duration) {
        self.closed.store(true, Ordering::Release);
        fail_pending(&self.pending);
        let _ = self.outbound.send(Message::Close(None));

        let handles = self.take_handles();
        if let Some((mut writer, mut reader)) = handles {
            let wait = Duration::from_secs(1).min(timeout.max(Duration::from_millis(100)));
            if tokio_timeout(wait, &mut writer).await.is_err() {
                writer.abort();
                let _ = writer.await;
            }
            if tokio_timeout(wait, &mut reader).await.is_err() {
                reader.abort();
                let _ = reader.await;
            }
        }

        fail_pending(&self.pending);
    }

    pub(super) fn abort_tasks(&self) {
        let handles = self.take_handles();
        if let Some((writer, reader)) = handles {
            writer.abort();
            reader.abort();
        }
    }

    fn take_handles(&self) -> Option<(JoinHandle<()>, JoinHandle<()>)> {
        self.handles
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
    }
}

fn map_connect_error(err: WsError) -> CdpError {
    match err {
        WsError::Url(url_error) => CdpError::InvalidUrl(url_error.to_string()),
        other => CdpError::ConnectFailed(other.to_string()),
    }
}

fn lock_pending(pending: &PendingMap) -> MutexGuard<'_, HashMap<u64, PendingSender>> {
    pending
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn remove_pending(pending: &PendingMap, id: u64) {
    lock_pending(pending).remove(&id);
}

fn dispatch_response(pending: &PendingMap, response: CdpResponse) {
    let Some(id) = response.id else {
        return;
    };
    let sender = lock_pending(pending).remove(&id);
    if let Some(sender) = sender {
        let _ = sender.send(Ok(response));
    }
}

fn fail_pending(pending: &PendingMap) {
    for (_, sender) in lock_pending(pending).drain() {
        let _ = sender.send(Err(CdpError::Closed));
    }
}
