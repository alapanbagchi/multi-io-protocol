//! Zero-injection Chrome DevTools Protocol input bridge.
//!
//! Provides a small async client and strongly typed payloads for driving
//! Chromium and Electron targets through the CDP `Input` domain, plus loopback
//! target discovery via `/json/list`.

#![forbid(unsafe_code)]

pub mod client;
pub mod discovery;
pub mod error;
pub mod protocol;

pub use client::{CdpClient, DEFAULT_COMMAND_TIMEOUT};
pub use discovery::{fetch_target_list, parse_target_list, CdpTargetInfo};
pub use error::CdpError;
pub use protocol::{
    CdpMouseButton, CdpRemoteError, CdpRequest, CdpResponse, DispatchKeyEventParams,
    DispatchMouseEventParams, InsertTextParams, KeyEventType, MouseEventType,
};
