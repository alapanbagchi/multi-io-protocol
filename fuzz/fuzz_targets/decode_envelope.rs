#![no_main]
//! Fuzz the untrusted binary IPC envelope and header decoders.

use libfuzzer_sys::fuzz_target;
use mio_proto::{decode_envelope, encode_envelope, MessageHeader};

fuzz_target!(|data: &[u8]| {
    // Header decoding must never panic on short, malformed, or oversized input.
    let _ = MessageHeader::decode(data);

    if let Ok(envelope) = decode_envelope(data) {
        // Any successfully decoded envelope must re-encode without panicking.
        let encoded =
            encode_envelope(&envelope).expect("decoded envelope must re-encode successfully");

        // The re-encoded wire frame must decode back to an identical envelope.
        let roundtrip =
            decode_envelope(&encoded).expect("re-encoded envelope must decode successfully");
        assert_eq!(
            envelope, roundtrip,
            "decoded envelope must survive an encode/decode roundtrip"
        );
    }
});
