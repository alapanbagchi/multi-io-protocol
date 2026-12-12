//! Bounds-checked little-endian binary reader.

use crate::error::ProtoError;

/// Safe, zero-panic cursor over an immutable byte slice.
#[derive(Debug, Clone)]
pub struct ByteReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> ByteReader<'a> {
    /// Creates a reader starting at the beginning of `data`.
    #[must_use]
    pub const fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    /// Number of unread bytes remaining.
    #[must_use]
    pub const fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }

    /// Returns `true` when no unread bytes remain.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.pos == self.data.len()
    }

    /// Fails if any unread bytes remain (used to reject trailing payload data).
    pub fn finish(self) -> Result<(), ProtoError> {
        if self.is_empty() {
            Ok(())
        } else {
            Err(ProtoError::TrailingBytes(self.remaining()))
        }
    }

    /// Ensures a count of at least-one-byte elements can fit in the remaining input.
    pub fn ensure_count(&self, count: usize) -> Result<(), ProtoError> {
        if count > self.remaining() {
            Err(ProtoError::UnexpectedEof {
                needed: count,
                remaining: self.remaining(),
            })
        } else {
            Ok(())
        }
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], ProtoError> {
        let remaining = self.remaining();
        if len > remaining {
            return Err(ProtoError::UnexpectedEof {
                needed: len,
                remaining,
            });
        }
        let start = self.pos;
        let end = start + len;
        self.pos = end;
        Ok(&self.data[start..end])
    }

    fn take_array<const N: usize>(&mut self) -> Result<[u8; N], ProtoError> {
        let bytes = self.take(N)?;
        let mut out = [0u8; N];
        out.copy_from_slice(bytes);
        Ok(out)
    }

    /// Reads one byte.
    pub fn read_u8(&mut self) -> Result<u8, ProtoError> {
        Ok(self.take_array::<1>()?[0])
    }

    /// Reads a little-endian `u16`.
    pub fn read_u16(&mut self) -> Result<u16, ProtoError> {
        Ok(u16::from_le_bytes(self.take_array()?))
    }

    /// Reads a little-endian `u32`.
    pub fn read_u32(&mut self) -> Result<u32, ProtoError> {
        Ok(u32::from_le_bytes(self.take_array()?))
    }

    /// Reads a little-endian `u64`.
    pub fn read_u64(&mut self) -> Result<u64, ProtoError> {
        Ok(u64::from_le_bytes(self.take_array()?))
    }

    /// Reads a little-endian `i32`.
    pub fn read_i32(&mut self) -> Result<i32, ProtoError> {
        Ok(i32::from_le_bytes(self.take_array()?))
    }

    /// Reads a finite little-endian IEEE-754 `f32`.
    pub fn read_f32(&mut self) -> Result<f32, ProtoError> {
        let value = f32::from_le_bytes(self.take_array()?);
        if value.is_finite() {
            Ok(value)
        } else {
            Err(ProtoError::InvalidFloat)
        }
    }

    /// Reads a strict boolean (`0` = false, `1` = true).
    pub fn read_bool(&mut self) -> Result<bool, ProtoError> {
        match self.read_u8()? {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(ProtoError::InvalidEnumValue {
                field: "bool",
                value: u64::from(other),
            }),
        }
    }

    /// Reads a `u32` length prefix and then that many raw bytes.
    pub fn read_bytes(&mut self) -> Result<Vec<u8>, ProtoError> {
        let len = self.read_u32()? as usize;
        let bytes = self.take(len)?;
        Ok(bytes.to_vec())
    }

    /// Reads a `u32` length prefix and raw bytes, rejecting lengths above `max`.
    pub fn read_bytes_limited(&mut self, max: usize) -> Result<Vec<u8>, ProtoError> {
        let len = self.read_u32()? as usize;
        if len > max {
            return Err(ProtoError::PayloadTooLarge { len, max });
        }
        let bytes = self.take(len)?;
        Ok(bytes.to_vec())
    }

    /// Reads a `u32` byte length followed by UTF-8 text.
    pub fn read_string(&mut self) -> Result<String, ProtoError> {
        let len = self.read_u32()? as usize;
        let bytes = self.take(len)?;
        std::str::from_utf8(bytes)
            .map(str::to_owned)
            .map_err(|_| ProtoError::InvalidUtf8)
    }

    /// Reads an optional string encoded as `0` (none) or `1` + string.
    pub fn read_option_string(&mut self) -> Result<Option<String>, ProtoError> {
        match self.read_u8()? {
            0 => Ok(None),
            1 => Ok(Some(self.read_string()?)),
            other => Err(ProtoError::InvalidEnumValue {
                field: "option tag",
                value: u64::from(other),
            }),
        }
    }
}
