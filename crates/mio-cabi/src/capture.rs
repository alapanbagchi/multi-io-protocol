//! Heap-allocated capture frame returned across the C ABI.

/// Heap-allocated encoded capture frame returned by `mio_capture_target`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MioCaptureFrame {
    /// Encoded image width in pixels.
    pub width: u32,
    /// Encoded image height in pixels.
    pub height: u32,
    /// Heap-allocated image bytes freed with `mio_free_bytes`.
    pub data: *mut u8,
    /// Byte length of `data`.
    pub data_len: usize,
}
