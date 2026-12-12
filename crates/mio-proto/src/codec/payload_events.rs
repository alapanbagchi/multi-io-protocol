//! Arbitration, safety, and telemetry event payload codecs (`0x0400-0x04FF`).

use crate::codec::reader::ByteReader;
use crate::codec::writer::ByteWriter;
use crate::error::ProtoError;
use crate::messages::{DeliveryTierChanged, HumanActivity, PolicyBlocked, SeatResume, SeatYield};
use crate::types::{
    invalid_enum, DeliveryTier, HumanActivityKind, PolicyReason, TierChangeReason, YieldReason,
};

pub(crate) fn encode_human_activity(
    w: &mut ByteWriter,
    msg: &HumanActivity,
) -> Result<(), ProtoError> {
    w.write_u32(msg.workspace_id);
    w.write_u8(msg.kind.as_u8());
    w.write_u32(msg.region_id);
    w.write_f32(msg.x)?;
    w.write_f32(msg.y)
}

pub(crate) fn decode_human_activity(r: &mut ByteReader<'_>) -> Result<HumanActivity, ProtoError> {
    let workspace_id = r.read_u32()?;
    let raw_kind = r.read_u8()?;
    let kind = HumanActivityKind::from_u8(raw_kind)
        .ok_or_else(|| invalid_enum("human_activity_kind", raw_kind))?;
    let region_id = r.read_u32()?;
    let x = r.read_f32()?;
    let y = r.read_f32()?;
    Ok(HumanActivity {
        workspace_id,
        kind,
        region_id,
        x,
        y,
    })
}

pub(crate) fn encode_seat_yield(w: &mut ByteWriter, msg: &SeatYield) -> Result<(), ProtoError> {
    w.write_u32(msg.seat_id);
    w.write_u8(msg.reason.as_u8());
    w.write_u32(msg.resume_after_ms);
    Ok(())
}

pub(crate) fn decode_seat_yield(r: &mut ByteReader<'_>) -> Result<SeatYield, ProtoError> {
    let seat_id = r.read_u32()?;
    let raw_reason = r.read_u8()?;
    let reason =
        YieldReason::from_u8(raw_reason).ok_or_else(|| invalid_enum("yield_reason", raw_reason))?;
    let resume_after_ms = r.read_u32()?;
    Ok(SeatYield {
        seat_id,
        reason,
        resume_after_ms,
    })
}

pub(crate) fn encode_seat_resume(w: &mut ByteWriter, msg: &SeatResume) -> Result<(), ProtoError> {
    w.write_u32(msg.seat_id);
    Ok(())
}

pub(crate) fn decode_seat_resume(r: &mut ByteReader<'_>) -> Result<SeatResume, ProtoError> {
    Ok(SeatResume {
        seat_id: r.read_u32()?,
    })
}

pub(crate) fn encode_delivery_tier_changed(
    w: &mut ByteWriter,
    msg: &DeliveryTierChanged,
) -> Result<(), ProtoError> {
    w.write_u32(msg.seat_id);
    w.write_u64(msg.window_id);
    w.write_u8(msg.new_tier.as_u8());
    w.write_u8(msg.reason.as_u8());
    Ok(())
}

pub(crate) fn decode_delivery_tier_changed(
    r: &mut ByteReader<'_>,
) -> Result<DeliveryTierChanged, ProtoError> {
    let seat_id = r.read_u32()?;
    let window_id = r.read_u64()?;
    let raw_tier = r.read_u8()?;
    let new_tier =
        DeliveryTier::from_u8(raw_tier).ok_or_else(|| invalid_enum("delivery_tier", raw_tier))?;
    let raw_reason = r.read_u8()?;
    let reason = TierChangeReason::from_u8(raw_reason)
        .ok_or_else(|| invalid_enum("tier_change_reason", raw_reason))?;
    Ok(DeliveryTierChanged {
        seat_id,
        window_id,
        new_tier,
        reason,
    })
}

pub(crate) fn encode_policy_blocked(
    w: &mut ByteWriter,
    msg: &PolicyBlocked,
) -> Result<(), ProtoError> {
    w.write_u32(msg.seat_id);
    w.write_u64(msg.window_id);
    w.write_u16(msg.policy_reason.as_u16());
    Ok(())
}

pub(crate) fn decode_policy_blocked(r: &mut ByteReader<'_>) -> Result<PolicyBlocked, ProtoError> {
    let seat_id = r.read_u32()?;
    let window_id = r.read_u64()?;
    let raw_reason = r.read_u16()?;
    let policy_reason = PolicyReason::from_u16(raw_reason)
        .ok_or_else(|| invalid_enum("policy_reason", raw_reason))?;
    Ok(PolicyBlocked {
        seat_id,
        window_id,
        policy_reason,
    })
}
