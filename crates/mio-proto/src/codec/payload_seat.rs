//! Seat, target binding, overlay, and SHM payload codecs (`0x0200-0x02FF`).

use crate::codec::reader::ByteReader;
use crate::codec::writer::ByteWriter;
use crate::constants::MAX_THEME_JSON_BYTES;
use crate::error::ProtoError;
use crate::messages::{
    BindTarget, ConfigureOverlay, CreateSeat, DestroySeat, OpenShmRing, SeatCreated, ShmRingReady,
    TargetBound,
};
use crate::types::{
    invalid_enum, DeliveryTier, KeymapFormat, LeaseMode, OverlayConfig, TargetKind,
};

pub(crate) fn encode_overlay_config(
    w: &mut ByteWriter,
    overlay: &OverlayConfig,
) -> Result<(), ProtoError> {
    w.write_bool(overlay.visible);
    w.write_bool(overlay.exclude_from_capture);
    w.write_u32(overlay.rgba_color);
    w.write_u8(overlay.cursor_style);
    w.write_string(&overlay.badge_text)?;
    if overlay.theme_json.len() > MAX_THEME_JSON_BYTES {
        return Err(ProtoError::TextTooLong {
            len: overlay.theme_json.len(),
            max: MAX_THEME_JSON_BYTES,
        });
    }
    w.write_string(&overlay.theme_json)
}

pub(crate) fn decode_overlay_config(r: &mut ByteReader<'_>) -> Result<OverlayConfig, ProtoError> {
    let visible = r.read_bool()?;
    let exclude_from_capture = r.read_bool()?;
    let rgba_color = r.read_u32()?;
    let cursor_style = r.read_u8()?;
    let badge_text = r.read_string()?;
    let theme_json = r.read_string()?;
    if theme_json.len() > MAX_THEME_JSON_BYTES {
        return Err(ProtoError::TextTooLong {
            len: theme_json.len(),
            max: MAX_THEME_JSON_BYTES,
        });
    }
    Ok(OverlayConfig {
        visible,
        exclude_from_capture,
        rgba_color,
        cursor_style,
        badge_text,
        theme_json,
    })
}

pub(crate) fn encode_create_seat(w: &mut ByteWriter, msg: &CreateSeat) -> Result<(), ProtoError> {
    w.write_u32(msg.workspace_id);
    w.write_string(&msg.label)?;
    w.write_u64(msg.requested_caps);
    w.write_u32(msg.flags);
    encode_overlay_config(w, &msg.overlay)
}

pub(crate) fn decode_create_seat(r: &mut ByteReader<'_>) -> Result<CreateSeat, ProtoError> {
    let workspace_id = r.read_u32()?;
    let label = r.read_string()?;
    let requested_caps = r.read_u64()?;
    let flags = r.read_u32()?;
    let overlay = decode_overlay_config(r)?;
    Ok(CreateSeat {
        workspace_id,
        label,
        requested_caps,
        flags,
        overlay,
    })
}

pub(crate) fn encode_seat_created(w: &mut ByteWriter, msg: &SeatCreated) -> Result<(), ProtoError> {
    w.write_u32(msg.seat_id);
    w.write_u64(msg.granted_caps);
    w.write_u8(msg.default_tier.as_u8());
    w.write_u8(msg.keymap_format.as_u8());
    w.write_bytes(&msg.keymap_fd_or_bytes)
}

pub(crate) fn decode_seat_created(r: &mut ByteReader<'_>) -> Result<SeatCreated, ProtoError> {
    let seat_id = r.read_u32()?;
    let granted_caps = r.read_u64()?;
    let raw_tier = r.read_u8()?;
    let default_tier =
        DeliveryTier::from_u8(raw_tier).ok_or_else(|| invalid_enum("delivery_tier", raw_tier))?;
    let raw_format = r.read_u8()?;
    let keymap_format = KeymapFormat::from_u8(raw_format)
        .ok_or_else(|| invalid_enum("keymap_format", raw_format))?;
    let keymap_fd_or_bytes = r.read_bytes()?;
    Ok(SeatCreated {
        seat_id,
        granted_caps,
        default_tier,
        keymap_format,
        keymap_fd_or_bytes,
    })
}

pub(crate) fn encode_destroy_seat(w: &mut ByteWriter, msg: &DestroySeat) -> Result<(), ProtoError> {
    w.write_u32(msg.seat_id);
    Ok(())
}

pub(crate) fn decode_destroy_seat(r: &mut ByteReader<'_>) -> Result<DestroySeat, ProtoError> {
    Ok(DestroySeat {
        seat_id: r.read_u32()?,
    })
}

pub(crate) fn encode_bind_target(w: &mut ByteWriter, msg: &BindTarget) -> Result<(), ProtoError> {
    w.write_u32(msg.seat_id);
    w.write_u8(msg.target_kind.as_u8());
    w.write_bytes(&msg.target_ref)?;
    w.write_u8(msg.lease_mode.as_u8());
    Ok(())
}

pub(crate) fn decode_bind_target(r: &mut ByteReader<'_>) -> Result<BindTarget, ProtoError> {
    let seat_id = r.read_u32()?;
    let raw_kind = r.read_u8()?;
    let target_kind =
        TargetKind::from_u8(raw_kind).ok_or_else(|| invalid_enum("target_kind", raw_kind))?;
    let target_ref = r.read_bytes()?;
    let raw_lease = r.read_u8()?;
    let lease_mode =
        LeaseMode::from_u8(raw_lease).ok_or_else(|| invalid_enum("lease_mode", raw_lease))?;
    Ok(BindTarget {
        seat_id,
        target_kind,
        target_ref,
        lease_mode,
    })
}

pub(crate) fn encode_target_bound(w: &mut ByteWriter, msg: &TargetBound) -> Result<(), ProtoError> {
    w.write_u32(msg.seat_id);
    w.write_u8(msg.resolved_tier.as_u8());
    w.write_u64(msg.granted_caps);
    w.write_u32(msg.lease_id);
    Ok(())
}

pub(crate) fn decode_target_bound(r: &mut ByteReader<'_>) -> Result<TargetBound, ProtoError> {
    let seat_id = r.read_u32()?;
    let raw_tier = r.read_u8()?;
    let resolved_tier =
        DeliveryTier::from_u8(raw_tier).ok_or_else(|| invalid_enum("delivery_tier", raw_tier))?;
    let granted_caps = r.read_u64()?;
    let lease_id = r.read_u32()?;
    Ok(TargetBound {
        seat_id,
        resolved_tier,
        granted_caps,
        lease_id,
    })
}

pub(crate) fn encode_configure_overlay(
    w: &mut ByteWriter,
    msg: &ConfigureOverlay,
) -> Result<(), ProtoError> {
    w.write_u32(msg.seat_id);
    encode_overlay_config(w, &msg.overlay)
}

pub(crate) fn decode_configure_overlay(
    r: &mut ByteReader<'_>,
) -> Result<ConfigureOverlay, ProtoError> {
    let seat_id = r.read_u32()?;
    let overlay = decode_overlay_config(r)?;
    Ok(ConfigureOverlay { seat_id, overlay })
}

pub(crate) fn encode_open_shm_ring(
    w: &mut ByteWriter,
    msg: &OpenShmRing,
) -> Result<(), ProtoError> {
    w.write_u32(msg.seat_id);
    w.write_u32(msg.capacity_entries);
    Ok(())
}

pub(crate) fn decode_open_shm_ring(r: &mut ByteReader<'_>) -> Result<OpenShmRing, ProtoError> {
    Ok(OpenShmRing {
        seat_id: r.read_u32()?,
        capacity_entries: r.read_u32()?,
    })
}

pub(crate) fn encode_shm_ring_ready(
    w: &mut ByteWriter,
    msg: &ShmRingReady,
) -> Result<(), ProtoError> {
    w.write_u32(msg.seat_id);
    w.write_string(&msg.shm_descriptor)?;
    w.write_u32(msg.ring_bytes);
    w.write_u64(msg.signal_handle);
    Ok(())
}

pub(crate) fn decode_shm_ring_ready(r: &mut ByteReader<'_>) -> Result<ShmRingReady, ProtoError> {
    Ok(ShmRingReady {
        seat_id: r.read_u32()?,
        shm_descriptor: r.read_string()?,
        ring_bytes: r.read_u32()?,
        signal_handle: r.read_u64()?,
    })
}
