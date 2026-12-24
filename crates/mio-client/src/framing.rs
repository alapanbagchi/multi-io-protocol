//! Safe envelope frame reading and writing over any byte stream.

use std::io::{Cursor, Empty, Read, Write};
use std::net::TcpStream;

use mio_proto::{
    decode_message, encode_envelope, Envelope, Message, MessageHeader, ProtoError, HEADER_LEN,
    MAX_PAYLOAD_LEN,
};

use crate::error::ClientError;

/// Bidirectional byte stream carrying MIO envelopes with optional readiness polling.
pub trait FrameStream: Read + Write {
    /// Non-blocking check for immediately readable bytes.
    ///
    /// Returns `Ok(Some(true))` when bytes are ready, `Ok(Some(false))` when
    /// idle, or `Ok(None)` when the transport does not support polling.
    fn try_poll_available(&self) -> Result<Option<bool>, ClientError> {
        Ok(None)
    }
}

impl FrameStream for Empty {}
impl FrameStream for TcpStream {}
impl FrameStream for Cursor<Vec<u8>> {}

/// Writes one MIO envelope (fixed 24-byte header plus payload) to `writer`.
///
/// The envelope is encoded with [`mio_proto::encode_envelope`] and carries
/// `seq_id`, `flags`, `timestamp_ns`, and the message opcode.
pub fn write_envelope<W: Write>(
    writer: &mut W,
    seq_id: u32,
    flags: u16,
    timestamp_ns: u64,
    msg: &Message,
) -> Result<(), ClientError> {
    let mut header = MessageHeader::new(msg.opcode(), seq_id, timestamp_ns);
    header.flags = flags;
    let envelope = Envelope {
        header,
        message: msg.clone(),
    };
    let frame = encode_envelope(&envelope)?;
    writer.write_all(&frame)?;
    writer.flush()?;
    Ok(())
}

/// Reads and decodes one MIO envelope from `reader`.
///
/// Reads the fixed 24-byte header first, validates the payload length against
/// [`MAX_PAYLOAD_LEN`], then reads the exact payload and decodes the message.
pub fn read_envelope<R: Read>(reader: &mut R) -> Result<Envelope, ClientError> {
    let mut header_bytes = [0u8; HEADER_LEN];
    read_exact_or_disconnect(reader, &mut header_bytes)?;
    let header = MessageHeader::decode(&header_bytes)?;

    if header.payload_len > MAX_PAYLOAD_LEN {
        return Err(ClientError::Protocol(ProtoError::PayloadTooLarge {
            len: header.payload_len as usize,
            max: MAX_PAYLOAD_LEN as usize,
        }));
    }

    let mut payload = vec![0u8; header.payload_len as usize];
    read_exact_or_disconnect(reader, &mut payload)?;
    let message = decode_message(header.msg_type, &payload)?;
    Ok(Envelope { header, message })
}

/// Fills `buf` completely, treating an early EOF as [`ClientError::Disconnected`].
fn read_exact_or_disconnect<R: Read>(reader: &mut R, buf: &mut [u8]) -> Result<(), ClientError> {
    let mut remaining = buf;
    while !remaining.is_empty() {
        match reader.read(remaining) {
            Ok(0) => return Err(ClientError::Disconnected),
            Ok(n) => {
                let (_, rest) = remaining.split_at_mut(n);
                remaining = rest;
            }
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {}
            Err(err) => return Err(ClientError::Io(err)),
        }
    }
    Ok(())
}
