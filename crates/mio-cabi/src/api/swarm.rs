//! Swarm coordination FFI entry points: lease transfer and region locks.

use mio_proto::Rect;

use super::ffi_guard;
use crate::status::MioStatus;
use crate::types::MioClient;

/// Transfers an exclusive window lease from one seat to another.
///
/// Writes the resolved delivery tier to `out_resolved_tier` and the lease
/// handle to `out_lease_id` when those pointers are non-null.
///
/// # Safety
/// `client` must be a valid handle; output pointers must be null or writable.
#[no_mangle]
pub unsafe extern "C" fn mio_transfer_lease(
    client: *mut MioClient,
    from_seat_id: u32,
    to_seat_id: u32,
    window_id: u64,
    out_resolved_tier: *mut u8,
    out_lease_id: *mut u32,
) -> MioStatus {
    ffi_guard(|| {
        if client.is_null() {
            return Err(MioStatus::NullPointer);
        }
        // SAFETY: `client` was checked for null.
        let client = unsafe { &mut *client };
        let bound = client
            .inner
            .transfer_lease(from_seat_id, to_seat_id, window_id)
            .map_err(|err| MioStatus::from(&err))?;
        if !out_resolved_tier.is_null() {
            // SAFETY: `out_resolved_tier` was checked for null.
            unsafe {
                *out_resolved_tier = bound.resolved_tier.as_u8();
            }
        }
        if !out_lease_id.is_null() {
            // SAFETY: `out_lease_id` was checked for null.
            unsafe {
                *out_lease_id = bound.lease_id;
            }
        }
        Ok(())
    })
}

/// Acquires a sub-region lock for a seat inside a window.
///
/// A zero `width` or `height` releases any existing region lock. Writes the
/// assigned lock handle (zero when released) to `out_lock_id` if non-null.
///
/// # Safety
/// `client` must be a valid handle and `out_lock_id` must be null or writable.
#[no_mangle]
pub unsafe extern "C" fn mio_acquire_region_lock(
    client: *mut MioClient,
    seat_id: u32,
    window_id: u64,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    out_lock_id: *mut u32,
) -> MioStatus {
    ffi_guard(|| {
        if client.is_null() {
            return Err(MioStatus::NullPointer);
        }
        // SAFETY: `client` was checked for null.
        let client = unsafe { &mut *client };
        let rect = Rect {
            x,
            y,
            width,
            height,
        };
        let ack = client
            .inner
            .acquire_region_lock(seat_id, window_id, rect)
            .map_err(|err| MioStatus::from(&err))?;
        if !out_lock_id.is_null() {
            // SAFETY: `out_lock_id` was checked for null.
            unsafe {
                *out_lock_id = ack.lock_id;
            }
        }
        Ok(())
    })
}
