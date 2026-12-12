//! Atomic input frame and operation payload codecs (`0x0300-0x03FF`).

use crate::codec::payload_input_ops::{decode_op, encode_op};
use crate::codec::reader::ByteReader;
use crate::codec::writer::ByteWriter;
use crate::constants::MAX_OPS_PER_FRAME;
use crate::error::ProtoError;
use crate::input::InputFrame;
use crate::messages::{FrameAck, SubmitFrame};
use crate::types::{invalid_enum, DeliveryTier};

pub(crate) fn encode_input_frame(w: &mut ByteWriter, frame: &InputFrame) -> Result<(), ProtoError> {
    frame.validate()?;
    w.write_u32(frame.seat_id);
    w.write_u32(frame.frame_seq);
    w.write_vec(&frame.ops, encode_op)
}

pub(crate) fn decode_input_frame(r: &mut ByteReader<'_>) -> Result<InputFrame, ProtoError> {
    let seat_id = r.read_u32()?;
    let frame_seq = r.read_u32()?;
    let count = r.read_u32()? as usize;
    if count > MAX_OPS_PER_FRAME {
        return Err(ProtoError::TooManyOps {
            count,
            max: MAX_OPS_PER_FRAME,
        });
    }
    r.ensure_count(count)?;
    let mut ops = Vec::with_capacity(count);
    for _ in 0..count {
        ops.push(decode_op(r)?);
    }
    let frame = InputFrame {
        seat_id,
        frame_seq,
        ops,
    };
    frame.validate()?;
    Ok(frame)
}

pub(crate) fn encode_submit_frame(w: &mut ByteWriter, msg: &SubmitFrame) -> Result<(), ProtoError> {
    encode_input_frame(w, &msg.frame)
}

pub(crate) fn decode_submit_frame(r: &mut ByteReader<'_>) -> Result<SubmitFrame, ProtoError> {
    Ok(SubmitFrame {
        frame: decode_input_frame(r)?,
    })
}

pub(crate) fn encode_frame_ack(w: &mut ByteWriter, msg: &FrameAck) -> Result<(), ProtoError> {
    w.write_u32(msg.seat_id);
    w.write_u32(msg.frame_seq);
    w.write_u8(msg.applied_tier.as_u8());
    w.write_u32(msg.latency_us);
    w.write_u16(msg.status);
    Ok(())
}

pub(crate) fn decode_frame_ack(r: &mut ByteReader<'_>) -> Result<FrameAck, ProtoError> {
    let seat_id = r.read_u32()?;
    let frame_seq = r.read_u32()?;
    let raw_tier = r.read_u8()?;
    let applied_tier =
        DeliveryTier::from_u8(raw_tier).ok_or_else(|| invalid_enum("delivery_tier", raw_tier))?;
    let latency_us = r.read_u32()?;
    let status = r.read_u16()?;
    Ok(FrameAck {
        seat_id,
        frame_seq,
        applied_tier,
        latency_us,
        status,
    })
}
