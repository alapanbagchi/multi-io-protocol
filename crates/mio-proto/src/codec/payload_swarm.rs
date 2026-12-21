//! Multi-agent swarm payload codecs: lease transfer and sub-window region locks
//! (`0x020A-0x020C`).

use crate::codec::reader::ByteReader;
use crate::codec::writer::ByteWriter;
use crate::error::ProtoError;
use crate::messages::{AcquireRegionLock, RegionLockAck, TransferLease};
use crate::types::Rect;

pub(crate) fn encode_transfer_lease(
    w: &mut ByteWriter,
    msg: &TransferLease,
) -> Result<(), ProtoError> {
    w.write_u32(msg.from_seat_id);
    w.write_u32(msg.to_seat_id);
    w.write_u64(msg.window_id);
    Ok(())
}

pub(crate) fn decode_transfer_lease(r: &mut ByteReader<'_>) -> Result<TransferLease, ProtoError> {
    let from_seat_id = r.read_u32()?;
    let to_seat_id = r.read_u32()?;
    let window_id = r.read_u64()?;
    Ok(TransferLease {
        from_seat_id,
        to_seat_id,
        window_id,
    })
}

pub(crate) fn encode_acquire_region_lock(
    w: &mut ByteWriter,
    msg: &AcquireRegionLock,
) -> Result<(), ProtoError> {
    w.write_u32(msg.seat_id);
    w.write_u64(msg.window_id);
    w.write_i32(msg.rect.x);
    w.write_i32(msg.rect.y);
    w.write_u32(msg.rect.width);
    w.write_u32(msg.rect.height);
    Ok(())
}

pub(crate) fn decode_acquire_region_lock(
    r: &mut ByteReader<'_>,
) -> Result<AcquireRegionLock, ProtoError> {
    let seat_id = r.read_u32()?;
    let window_id = r.read_u64()?;
    let x = r.read_i32()?;
    let y = r.read_i32()?;
    let width = r.read_u32()?;
    let height = r.read_u32()?;
    Ok(AcquireRegionLock {
        seat_id,
        window_id,
        rect: Rect {
            x,
            y,
            width,
            height,
        },
    })
}

pub(crate) fn encode_region_lock_ack(
    w: &mut ByteWriter,
    msg: &RegionLockAck,
) -> Result<(), ProtoError> {
    w.write_u32(msg.seat_id);
    w.write_u64(msg.window_id);
    w.write_u32(msg.lock_id);
    Ok(())
}

pub(crate) fn decode_region_lock_ack(r: &mut ByteReader<'_>) -> Result<RegionLockAck, ProtoError> {
    let seat_id = r.read_u32()?;
    let window_id = r.read_u64()?;
    let lock_id = r.read_u32()?;
    Ok(RegionLockAck {
        seat_id,
        window_id,
        lock_id,
    })
}
