//! Little-endian binary writer for protocol payloads.

use crate::constants::MAX_PAYLOAD_LEN;
use crate::error::ProtoError;

/// Append-only writer producing a little-endian binary payload.
#[derive(Debug, Default, Clone)]
pub struct ByteWriter {
    buf: Vec<u8>,
}

impl ByteWriter {
    /// Creates an empty writer.
    #[must_use]
    pub const fn new() -> Self {
        Self { buf: Vec::new() }
    }

    /// Creates an empty writer with preallocated capacity.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            buf: Vec::with_capacity(capacity),
        }
    }

    /// Current number of written bytes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.buf.len()
    }

    /// Returns `true` when nothing has been written.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    /// Consumes the writer and returns the underlying buffer.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    /// Writes one byte.
    pub fn write_u8(&mut self, value: u8) {
        self.buf.push(value);
    }

    /// Writes a little-endian `u16`.
    pub fn write_u16(&mut self, value: u16) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    /// Writes a little-endian `u32`.
    pub fn write_u32(&mut self, value: u32) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    /// Writes a little-endian `u64`.
    pub fn write_u64(&mut self, value: u64) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    /// Writes a little-endian `i32`.
    pub fn write_i32(&mut self, value: i32) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    /// Writes a finite little-endian IEEE-754 `f32`.
    pub fn write_f32(&mut self, value: f32) -> Result<(), ProtoError> {
        if !value.is_finite() {
            return Err(ProtoError::InvalidFloat);
        }
        self.buf.extend_from_slice(&value.to_le_bytes());
        Ok(())
    }

    /// Writes a boolean as `0` or `1`.
    pub fn write_bool(&mut self, value: bool) {
        self.write_u8(u8::from(value));
    }

    /// Writes a `u32` length prefix followed by raw bytes.
    pub fn write_bytes(&mut self, bytes: &[u8]) -> Result<(), ProtoError> {
        let len = u32::try_from(bytes.len()).map_err(|_| ProtoError::PayloadTooLarge {
            len: bytes.len(),
            max: MAX_PAYLOAD_LEN as usize,
        })?;
        if len > MAX_PAYLOAD_LEN {
            return Err(ProtoError::PayloadTooLarge {
                len: bytes.len(),
                max: MAX_PAYLOAD_LEN as usize,
            });
        }
        self.write_u32(len);
        self.buf.extend_from_slice(bytes);
        Ok(())
    }

    /// Writes a `u32` byte length followed by UTF-8 string bytes.
    pub fn write_string(&mut self, value: &str) -> Result<(), ProtoError> {
        self.write_bytes(value.as_bytes())
    }

    /// Writes an optional string as `0` (none) or `1` + string.
    pub fn write_option_string(&mut self, value: Option<&str>) -> Result<(), ProtoError> {
        match value {
            None => {
                self.write_u8(0);
                Ok(())
            }
            Some(text) => {
                self.write_u8(1);
                self.write_string(text)
            }
        }
    }

    /// Writes a `u32` element count and invokes `write_item` for each element.
    pub fn write_vec<T>(
        &mut self,
        items: &[T],
        mut write_item: impl FnMut(&mut Self, &T) -> Result<(), ProtoError>,
    ) -> Result<(), ProtoError> {
        let count = u32::try_from(items.len()).map_err(|_| ProtoError::PayloadTooLarge {
            len: items.len(),
            max: MAX_PAYLOAD_LEN as usize,
        })?;
        self.write_u32(count);
        for item in items {
            write_item(self, item)?;
        }
        Ok(())
    }
}
