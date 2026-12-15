//! Async Tokio framing helpers for MIO wire envelopes.

use std::io::ErrorKind;

use mio_proto::{
    decode_message, encode_envelope, Envelope, Message, MessageHeader, ProtoError, HEADER_LEN,
};
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Errors produced while reading or writing an async wire envelope.
#[derive(Debug, Error)]
pub enum FramingError {
    /// Transport I/O failure.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// Wire protocol encoding or decoding failure.
    #[error("protocol error: {0}")]
    Protocol(#[from] ProtoError),
    /// The peer closed the stream cleanly before sending another frame.
    #[error("connection closed")]
    Eof,
}

/// Reads one complete envelope from an async reader.
///
/// Returns [`FramingError::Eof`] when the stream ends at a frame boundary.
pub async fn read_envelope<R: AsyncRead + Unpin>(reader: &mut R) -> Result<Envelope, FramingError> {
    let mut header_bytes = [0u8; HEADER_LEN];
    read_first_byte(reader, &mut header_bytes).await?;
    reader.read_exact(&mut header_bytes[1..]).await?;
    let header = MessageHeader::decode(&header_bytes)?;

    let mut payload = vec![0u8; header.payload_len as usize];
    reader.read_exact(&mut payload).await?;
    let message = decode_message(header.msg_type, &payload)?;
    Ok(Envelope { header, message })
}

/// Writes one complete envelope to an async writer and flushes it.
pub async fn write_envelope<W: AsyncWrite + Unpin>(
    writer: &mut W,
    seq_id: u32,
    flags: u16,
    timestamp_ns: u64,
    message: &Message,
) -> Result<(), FramingError> {
    let mut header = MessageHeader::new(message.opcode(), seq_id, timestamp_ns);
    header.flags = flags;
    let envelope = Envelope {
        header,
        message: message.clone(),
    };
    let bytes = encode_envelope(&envelope)?;
    writer.write_all(&bytes).await?;
    writer.flush().await?;
    Ok(())
}

/// Reads the first header byte, mapping a clean EOF to [`FramingError::Eof`].
async fn read_first_byte<R: AsyncRead + Unpin>(
    reader: &mut R,
    header_bytes: &mut [u8; HEADER_LEN],
) -> Result<(), FramingError> {
    loop {
        match reader.read(&mut header_bytes[..1]).await {
            Ok(0) => return Err(FramingError::Eof),
            Ok(_) => return Ok(()),
            Err(err) if err.kind() == ErrorKind::Interrupted => {}
            Err(err) => return Err(FramingError::Io(err)),
        }
    }
}
