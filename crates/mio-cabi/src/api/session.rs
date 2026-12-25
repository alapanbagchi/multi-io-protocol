//! Session lifecycle and event FFI entry points.

use std::ffi::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;

use mio_client::ClientConfig;

use super::{connect_inner, ffi_guard};
use crate::convert::{c_str_to_string, proto_event_to_c};
use crate::status::MioStatus;
use crate::types::{MioClient, MioEvent, MioHelloConfig};

/// Connects to `mio-daemon` and writes a newly allocated client handle.
///
/// # Safety
/// `endpoint` and `cfg.client_name` must be valid NUL-terminated C strings.
/// `cfg` must point to a readable [`MioHelloConfig`] and `out_client` to a
/// writable `MioClient*` slot. All other pointer combinations are rejected.
#[no_mangle]
pub unsafe extern "C" fn mio_connect(
    endpoint: *const c_char,
    cfg: *const MioHelloConfig,
    out_client: *mut *mut MioClient,
) -> MioStatus {
    ffi_guard(|| {
        if out_client.is_null() {
            return Err(MioStatus::NullPointer);
        }
        // SAFETY: `out_client` was checked for null and points to caller memory.
        unsafe {
            *out_client = ptr::null_mut();
        }
        if endpoint.is_null() || cfg.is_null() {
            return Err(MioStatus::NullPointer);
        }
        // SAFETY: `cfg` was checked for null and is expected to be readable.
        let cfg = unsafe { &*cfg };
        let auth_token = if cfg.auth_token.is_null() {
            Vec::new()
        } else {
            // SAFETY: `cfg.auth_token` is non-null and NUL-terminated per caller contract.
            unsafe { c_str_to_string(cfg.auth_token)? }.into_bytes()
        };
        let config = ClientConfig {
            // SAFETY: `endpoint` is a readable NUL-terminated C string per caller contract.
            endpoint: unsafe { c_str_to_string(endpoint)? },
            // SAFETY: `cfg.client_name` is a readable NUL-terminated string per contract.
            client_name: unsafe { c_str_to_string(cfg.client_name)? },
            requested_caps: cfg.requested_caps,
            heartbeat_ms: cfg.heartbeat_ms,
            auth_token,
        };
        let inner = connect_inner(config)?;
        let handle = Box::new(MioClient { inner });
        // SAFETY: `out_client` was checked for null and points to caller memory.
        unsafe {
            *out_client = Box::into_raw(handle);
        }
        Ok(())
    })
}

/// Sends a heartbeat `Ping` and writes the daemon's monotonic timestamp.
///
/// # Safety
/// `client` must be a valid handle from [`mio_connect`] and
/// `out_daemon_time_ns` must be writable.
#[no_mangle]
pub unsafe extern "C" fn mio_ping(
    client: *mut MioClient,
    nonce: u64,
    out_daemon_time_ns: *mut u64,
) -> MioStatus {
    ffi_guard(|| {
        if client.is_null() || out_daemon_time_ns.is_null() {
            return Err(MioStatus::NullPointer);
        }
        // SAFETY: Both pointers were checked for null.
        let client = unsafe { &mut *client };
        let pong = client
            .inner
            .ping(nonce)
            .map_err(|err| MioStatus::from(&err))?;
        // SAFETY: `out_daemon_time_ns` was checked for null.
        unsafe {
            *out_daemon_time_ns = pong.daemon_time_ns;
        }
        Ok(())
    })
}

/// Polls for the next asynchronous event, waiting up to `timeout_ms`.
///
/// When no event arrives, `out_event->kind` is set to `MioEventKind::None`.
///
/// # Safety
/// `client` must be a valid handle and `out_event` writable.
#[no_mangle]
pub unsafe extern "C" fn mio_poll_event(
    client: *mut MioClient,
    timeout_ms: u32,
    out_event: *mut MioEvent,
) -> MioStatus {
    ffi_guard(|| {
        if client.is_null() || out_event.is_null() {
            return Err(MioStatus::NullPointer);
        }
        // SAFETY: `client` was checked for null.
        let client = unsafe { &mut *client };
        let message = client
            .inner
            .poll_event(timeout_ms)
            .map_err(|err| MioStatus::from(&err))?;
        let event = match message {
            Some(message) => proto_event_to_c(&message),
            None => MioEvent::default(),
        };
        // SAFETY: `out_event` was checked for null.
        unsafe {
            *out_event = event;
        }
        Ok(())
    })
}

/// Sends a best-effort `Goodbye` and frees the client handle.
///
/// Passing `NULL` is a harmless no-op.
///
/// # Safety
/// `client` must either be `NULL` or a handle previously returned by
/// [`mio_connect`] that has not already been disconnected.
#[no_mangle]
pub unsafe extern "C" fn mio_disconnect(client: *mut MioClient) {
    if client.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `client` is non-null and was allocated by `Box::into_raw`.
        let mut handle = unsafe { Box::from_raw(client) };
        let _ = handle.inner.goodbye(0);
        drop(handle);
    }));
}
