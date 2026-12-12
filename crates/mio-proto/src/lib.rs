#![forbid(unsafe_code)]
//! MIO wire protocol types, binary codec, and USB HID keymaps.

pub mod codec;
pub mod constants;
pub mod error;
pub mod header;
pub mod hid;
pub mod input;
pub mod messages;
pub mod shm;
pub mod types;

pub use codec::{
    decode_envelope, decode_message, encode_envelope, encode_message, ByteReader, ByteWriter,
};
pub use constants::*;
pub use error::{ErrorCode, ProtoError};
pub use header::MessageHeader;
pub use hid::*;
pub use input::*;
pub use messages::*;
pub use shm::ShmInputRecord;
pub use types::*;
