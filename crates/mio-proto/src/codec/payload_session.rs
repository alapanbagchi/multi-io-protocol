//! Session and handshake payload codecs (`0x0001-0x00FF`).

use crate::codec::reader::ByteReader;
use crate::codec::writer::ByteWriter;
use crate::error::{ErrorCode, ProtoError};
use crate::messages::{Error, Goodbye, Hello, HelloAck, Ping, Pong};
use crate::types::{invalid_enum, OsKind};

pub(crate) fn encode_hello(w: &mut ByteWriter, msg: &Hello) -> Result<(), ProtoError> {
    w.write_string(&msg.client_name)?;
    w.write_u32(msg.client_pid);
    w.write_u64(msg.requested_caps);
    w.write_u32(msg.heartbeat_ms);
    w.write_bytes(&msg.auth_token)
}

pub(crate) fn decode_hello(r: &mut ByteReader<'_>) -> Result<Hello, ProtoError> {
    Ok(Hello {
        client_name: r.read_string()?,
        client_pid: r.read_u32()?,
        requested_caps: r.read_u64()?,
        heartbeat_ms: r.read_u32()?,
        auth_token: r.read_bytes()?,
    })
}

pub(crate) fn encode_hello_ack(w: &mut ByteWriter, msg: &HelloAck) -> Result<(), ProtoError> {
    w.write_u32(msg.session_id);
    w.write_string(&msg.daemon_version)?;
    w.write_u8(msg.os_kind.as_u8());
    w.write_u64(msg.granted_caps);
    w.write_u32(msg.heartbeat_ms);
    Ok(())
}

pub(crate) fn decode_hello_ack(r: &mut ByteReader<'_>) -> Result<HelloAck, ProtoError> {
    let session_id = r.read_u32()?;
    let daemon_version = r.read_string()?;
    let raw_os = r.read_u8()?;
    let os_kind = OsKind::from_u8(raw_os).ok_or_else(|| invalid_enum("os_kind", raw_os))?;
    let granted_caps = r.read_u64()?;
    let heartbeat_ms = r.read_u32()?;
    Ok(HelloAck {
        session_id,
        daemon_version,
        os_kind,
        granted_caps,
        heartbeat_ms,
    })
}

pub(crate) fn encode_ping(w: &mut ByteWriter, msg: &Ping) -> Result<(), ProtoError> {
    w.write_u64(msg.nonce);
    Ok(())
}

pub(crate) fn decode_ping(r: &mut ByteReader<'_>) -> Result<Ping, ProtoError> {
    Ok(Ping {
        nonce: r.read_u64()?,
    })
}

pub(crate) fn encode_pong(w: &mut ByteWriter, msg: &Pong) -> Result<(), ProtoError> {
    w.write_u64(msg.nonce);
    w.write_u64(msg.daemon_time_ns);
    Ok(())
}

pub(crate) fn decode_pong(r: &mut ByteReader<'_>) -> Result<Pong, ProtoError> {
    Ok(Pong {
        nonce: r.read_u64()?,
        daemon_time_ns: r.read_u64()?,
    })
}

pub(crate) fn encode_error(w: &mut ByteWriter, msg: &Error) -> Result<(), ProtoError> {
    w.write_u32(msg.ref_seq_id);
    w.write_u16(msg.error_code.as_u16());
    w.write_u32(msg.seat_id);
    w.write_string(&msg.message)
}

pub(crate) fn decode_error(r: &mut ByteReader<'_>) -> Result<Error, ProtoError> {
    let ref_seq_id = r.read_u32()?;
    let raw_code = r.read_u16()?;
    let error_code =
        ErrorCode::from_u16(raw_code).ok_or_else(|| invalid_enum("error_code", raw_code))?;
    let seat_id = r.read_u32()?;
    let message = r.read_string()?;
    Ok(Error {
        ref_seq_id,
        error_code,
        seat_id,
        message,
    })
}

pub(crate) fn encode_goodbye(w: &mut ByteWriter, msg: &Goodbye) -> Result<(), ProtoError> {
    w.write_u16(msg.reason);
    Ok(())
}

pub(crate) fn decode_goodbye(r: &mut ByteReader<'_>) -> Result<Goodbye, ProtoError> {
    Ok(Goodbye {
        reason: r.read_u16()?,
    })
}
