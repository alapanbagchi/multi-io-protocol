//! Asynchronous WebSocket client for the Chrome DevTools Protocol.
//!
//! A background reader task multiplexes inbound responses into per-request
//! `oneshot` channels, while a background writer task serializes outbound
//! frames. Requests are matched to responses by a local monotonic id.

mod transport;

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use crate::error::CdpError;
use crate::protocol::{
    CdpRequest, DispatchKeyEventParams, DispatchMouseEventParams, InsertTextParams,
};

use transport::TransportIo;

/// Default timeout applied to each CDP command response.
pub const DEFAULT_COMMAND_TIMEOUT: Duration = Duration::from_secs(2);

/// Async CDP client connected to a Chromium/Electron debugger WebSocket.
pub struct CdpClient {
    next_id: AtomicU64,
    timeout: Duration,
    io: TransportIo,
}

impl fmt::Debug for CdpClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CdpClient")
            .field("next_id", &self.next_id.load(Ordering::Relaxed))
            .field("timeout", &self.timeout)
            .field("closed", &self.io.is_closed())
            .finish_non_exhaustive()
    }
}

impl CdpClient {
    /// Connects to `ws_url` using the default two-second command timeout.
    pub async fn connect(ws_url: &str) -> Result<Self, CdpError> {
        Self::connect_with_timeout(ws_url, DEFAULT_COMMAND_TIMEOUT).await
    }

    /// Connects to `ws_url` with an explicit per-command timeout.
    pub async fn connect_with_timeout(ws_url: &str, timeout: Duration) -> Result<Self, CdpError> {
        if !ws_url.starts_with("ws://") && !ws_url.starts_with("wss://") {
            return Err(CdpError::InvalidUrl(ws_url.to_owned()));
        }

        let io = transport::connect(ws_url).await?;
        Ok(Self {
            next_id: AtomicU64::new(1),
            timeout,
            io,
        })
    }

    /// Returns the configured per-command response timeout.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Replaces the per-command response timeout.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Reports whether the connection has been closed locally or by the peer.
    pub fn is_closed(&self) -> bool {
        self.io.is_closed()
    }

    /// Dispatches an `Input.dispatchMouseEvent` command.
    pub async fn dispatch_mouse_event(
        &self,
        params: DispatchMouseEventParams,
    ) -> Result<(), CdpError> {
        self.send_raw("Input.dispatchMouseEvent", params)
            .await
            .map(|_| ())
    }

    /// Dispatches an `Input.dispatchKeyEvent` command.
    pub async fn dispatch_key_event(&self, params: DispatchKeyEventParams) -> Result<(), CdpError> {
        self.send_raw("Input.dispatchKeyEvent", params)
            .await
            .map(|_| ())
    }

    /// Inserts UTF-8 text using `Input.insertText`.
    pub async fn insert_text(&self, text: &str) -> Result<(), CdpError> {
        let params = InsertTextParams::new(text);
        self.send_raw("Input.insertText", params).await.map(|_| ())
    }

    /// Sends an arbitrary CDP method and returns its `result` payload.
    pub async fn send_raw(
        &self,
        method: &'static str,
        params: impl Serialize,
    ) -> Result<Value, CdpError> {
        if self.is_closed() {
            return Err(CdpError::Closed);
        }

        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let request = CdpRequest::new(id, method, params);
        let payload = serde_json::to_string(&request)?;
        let response = self.io.send_request(id, payload, self.timeout).await?;

        if let Some(error) = response.error {
            return Err(CdpError::RemoteError {
                code: error.code,
                message: error.message,
            });
        }
        Ok(response.result.unwrap_or(Value::Null))
    }

    /// Sends a WebSocket close frame and waits briefly for a clean shutdown.
    pub async fn close(&self) -> Result<(), CdpError> {
        self.io.close(self.timeout).await;
        Ok(())
    }
}

impl Drop for CdpClient {
    fn drop(&mut self) {
        self.io.abort_tasks();
    }
}
