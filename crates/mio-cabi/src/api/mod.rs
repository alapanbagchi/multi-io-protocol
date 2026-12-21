//! Exported `extern "C"` entry points for the MIO C ABI.

mod overlay;
mod query;
mod query_support;
mod seat;
mod session;
mod swarm;

use std::panic::{catch_unwind, AssertUnwindSafe};

use mio_client::ClientConfig;

use crate::status::MioStatus;

pub use overlay::mio_configure_overlay;
pub use query::{
    mio_bind_target, mio_capture_target, mio_free_bytes, mio_free_string, mio_inspect_window_json,
    mio_list_windows_json, mio_list_workspaces_json, mio_resume_emergency_stop,
};
pub use seat::{mio_create_seat, mio_destroy_seat, mio_submit_frame};
pub use session::{mio_connect, mio_disconnect, mio_ping, mio_poll_event};
pub use swarm::{mio_acquire_region_lock, mio_transfer_lease};

pub(crate) type ClientResult<T> = Result<T, MioStatus>;

/// Runs an FFI body while catching panics and mapping to a status code.
fn ffi_guard<F>(f: F) -> MioStatus
where
    F: FnOnce() -> ClientResult<()>,
{
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(())) => MioStatus::Ok,
        Ok(Err(status)) => status,
        Err(_) => MioStatus::Panic,
    }
}

#[cfg(windows)]
fn connect_inner(config: ClientConfig) -> ClientResult<mio_client::MioClient> {
    mio_client::MioClient::connect(config).map_err(|err| MioStatus::from(&err))
}

#[cfg(not(windows))]
fn connect_inner(_config: ClientConfig) -> ClientResult<mio_client::MioClient> {
    Err(MioStatus::IoError)
}
