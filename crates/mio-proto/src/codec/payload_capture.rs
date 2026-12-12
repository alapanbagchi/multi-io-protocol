//! Window/region capture payload codecs (`0x0114-0x0115`).

use crate::codec::reader::ByteReader;
use crate::codec::writer::ByteWriter;
use crate::constants::MAX_CAPTURE_BYTES;
use crate::error::ProtoError;
use crate::messages::{CaptureFrame, CaptureTarget};

pub(crate) fn encode_capture_target(
    w: &mut ByteWriter,
    msg: &CaptureTarget,
) -> Result<(), ProtoError> {
    w.write_u32(msg.workspace_id);
    w.write_u64(msg.window_id);
    w.write_u32(msg.region_id);
    w.write_u32(msg.max_width);
    Ok(())
}

pub(crate) fn decode_capture_target(r: &mut ByteReader<'_>) -> Result<CaptureTarget, ProtoError> {
    Ok(CaptureTarget {
        workspace_id: r.read_u32()?,
        window_id: r.read_u64()?,
        region_id: r.read_u32()?,
        max_width: r.read_u32()?,
    })
}

pub(crate) fn encode_capture_frame(
    w: &mut ByteWriter,
    msg: &CaptureFrame,
) -> Result<(), ProtoError> {
    if msg.data.len() > MAX_CAPTURE_BYTES {
        return Err(ProtoError::PayloadTooLarge {
            len: msg.data.len(),
            max: MAX_CAPTURE_BYTES,
        });
    }
    w.write_u32(msg.width);
    w.write_u32(msg.height);
    w.write_string(&msg.mime_type)?;
    w.write_bytes(&msg.data)
}

pub(crate) fn decode_capture_frame(r: &mut ByteReader<'_>) -> Result<CaptureFrame, ProtoError> {
    Ok(CaptureFrame {
        width: r.read_u32()?,
        height: r.read_u32()?,
        mime_type: r.read_string()?,
        data: r.read_bytes_limited(MAX_CAPTURE_BYTES)?,
    })
}
