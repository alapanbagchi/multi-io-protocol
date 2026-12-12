//! Fixed 24-byte little-endian wire envelope header.

use crate::constants::{HEADER_LEN, MAGIC, MAX_PAYLOAD_LEN, VER_MAJOR};
use crate::error::ProtoError;

/// Fixed-size header prefixing every control-plane message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MessageHeader {
    /// Protocol magic, always [`MAGIC`].
    pub magic: u16,
    /// Protocol major version.
    pub ver_major: u8,
    /// Protocol minor version.
    pub ver_minor: u8,
    /// Opcode identifying the message kind.
    pub msg_type: u16,
    /// Envelope flag bitmask.
    pub flags: u16,
    /// Byte length of the payload that follows the header.
    pub payload_len: u32,
    /// Monotonic per-direction sequence number.
    pub seq_id: u32,
    /// Monotonic clock timestamp in nanoseconds.
    pub timestamp_ns: u64,
}

impl MessageHeader {
    /// Creates a header with valid magic/version and zeroed metadata.
    #[must_use]
    pub const fn new(msg_type: u16, seq_id: u32, timestamp_ns: u64) -> Self {
        Self {
            magic: MAGIC,
            ver_major: VER_MAJOR,
            ver_minor: crate::constants::VER_MINOR,
            msg_type,
            flags: 0,
            payload_len: 0,
            seq_id,
            timestamp_ns,
        }
    }

    /// Encodes the header into a fixed 24-byte buffer.
    pub fn encode(&self, out: &mut [u8; HEADER_LEN]) {
        out[0..2].copy_from_slice(&self.magic.to_le_bytes());
        out[2] = self.ver_major;
        out[3] = self.ver_minor;
        out[4..6].copy_from_slice(&self.msg_type.to_le_bytes());
        out[6..8].copy_from_slice(&self.flags.to_le_bytes());
        out[8..12].copy_from_slice(&self.payload_len.to_le_bytes());
        out[12..16].copy_from_slice(&self.seq_id.to_le_bytes());
        out[16..24].copy_from_slice(&self.timestamp_ns.to_le_bytes());
    }

    /// Returns the encoded 24-byte header.
    #[must_use]
    pub fn to_bytes(&self) -> [u8; HEADER_LEN] {
        let mut out = [0u8; HEADER_LEN];
        self.encode(&mut out);
        out
    }

    /// Decodes and validates a header from the start of `bytes`.
    ///
    /// Trailing bytes after the 24-byte header are ignored here; envelope
    /// decoding is responsible for checking the total frame length.
    pub fn decode(bytes: &[u8]) -> Result<Self, ProtoError> {
        let prefix = bytes.get(..HEADER_LEN).ok_or(ProtoError::UnexpectedEof {
            needed: HEADER_LEN,
            remaining: bytes.len(),
        })?;
        let mut head = [0u8; HEADER_LEN];
        head.copy_from_slice(prefix);

        let magic = u16::from_le_bytes([head[0], head[1]]);
        if magic != MAGIC {
            return Err(ProtoError::InvalidMagic(magic));
        }

        let ver_major = head[2];
        if ver_major != VER_MAJOR {
            return Err(ProtoError::VersionMismatch(ver_major));
        }

        let ver_minor = head[3];
        let msg_type = u16::from_le_bytes([head[4], head[5]]);
        let flags = u16::from_le_bytes([head[6], head[7]]);
        let payload_len = u32::from_le_bytes([head[8], head[9], head[10], head[11]]);
        if payload_len > MAX_PAYLOAD_LEN {
            return Err(ProtoError::PayloadTooLarge {
                len: payload_len as usize,
                max: MAX_PAYLOAD_LEN as usize,
            });
        }
        let seq_id = u32::from_le_bytes([head[12], head[13], head[14], head[15]]);
        let timestamp_ns = u64::from_le_bytes([
            head[16], head[17], head[18], head[19], head[20], head[21], head[22], head[23],
        ]);

        Ok(Self {
            magic,
            ver_major,
            ver_minor,
            msg_type,
            flags,
            payload_len,
            seq_id,
            timestamp_ns,
        })
    }
}
