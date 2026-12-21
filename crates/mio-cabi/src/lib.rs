//! Stable C ABI client library for MIO.
//!
//! This crate exposes a flat `extern "C"` surface over [`mio_client`] and
//! re-exports the `#[repr(C)]` types and status codes used by `include/mio.h`.

// FFI entry points validate every raw pointer argument for null before use and
// catch panics at the boundary, so they remain safe `extern "C"` functions
// while necessarily dereferencing caller-provided pointers internally.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

pub mod api;
mod capture;
pub mod convert;
pub mod status;
pub mod types;

pub use api::{
    mio_acquire_region_lock, mio_bind_target, mio_capture_target, mio_configure_overlay,
    mio_connect, mio_create_seat, mio_destroy_seat, mio_disconnect, mio_free_bytes,
    mio_free_string, mio_inspect_window_json, mio_list_windows_json, mio_list_workspaces_json,
    mio_ping, mio_poll_event, mio_resume_emergency_stop, mio_submit_frame, mio_transfer_lease,
};
pub use convert::{c_op_to_proto, c_str_to_string, opt_c_str_to_string, proto_event_to_c};
pub use status::MioStatus;
pub use types::{
    MioCaptureFrame, MioClient, MioEvent, MioEventKind, MioFrameAck, MioHelloConfig, MioInputOp,
    MioInputOpKind, MioOverlayConfig, MioSeatConfig,
};
