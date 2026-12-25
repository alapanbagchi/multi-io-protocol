//! Dynamic overlay reconfiguration FFI entry point.

use mio_proto::OverlayConfig;

use super::ffi_guard;
use crate::convert::{c_str_to_string, opt_c_str_to_string};
use crate::status::MioStatus;
use crate::types::{MioClient, MioOverlayConfig};

/// Reconfigures an existing seat's overlay geometry, badge, and cursor theme.
///
/// # Safety
/// `client` must be a valid handle and `cfg` readable (including its string
/// fields).
#[no_mangle]
pub unsafe extern "C" fn mio_configure_overlay(
    client: *mut MioClient,
    seat_id: u32,
    cfg: *const MioOverlayConfig,
) -> MioStatus {
    ffi_guard(|| {
        if client.is_null() || cfg.is_null() {
            return Err(MioStatus::NullPointer);
        }
        // SAFETY: All pointers were checked for null.
        let client = unsafe { &mut *client };
        let cfg = unsafe { &*cfg };
        let overlay = OverlayConfig {
            visible: cfg.visible,
            exclude_from_capture: cfg.exclude_from_capture,
            rgba_color: cfg.rgba_color,
            cursor_style: cfg.cursor_style,
            // SAFETY: `cfg.badge_text` is readable and NUL-terminated per caller contract.
            badge_text: unsafe { c_str_to_string(cfg.badge_text)? },
            // SAFETY: `cfg.theme_json` is null or a valid NUL-terminated string per contract.
            theme_json: unsafe { opt_c_str_to_string(cfg.theme_json)? },
        };
        client
            .inner
            .configure_overlay(seat_id, overlay)
            .map_err(|err| MioStatus::from(&err))
    })
}
