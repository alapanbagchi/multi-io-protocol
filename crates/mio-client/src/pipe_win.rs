//! Windows Named Pipe transport with all `unsafe` FFI isolated here.

use std::io::{self, Read, Write};

use windows::core::HSTRING;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_BROKEN_PIPE, ERROR_NO_DATA, ERROR_PIPE_BUSY, ERROR_PIPE_NOT_CONNECTED,
    GENERIC_READ, GENERIC_WRITE, HANDLE, WIN32_ERROR,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE,
    OPEN_EXISTING,
};
use windows::Win32::System::Pipes::{PeekNamedPipe, WaitNamedPipeW};

use crate::error::ClientError;
use crate::framing::FrameStream;

const CONNECT_ATTEMPTS: usize = 5;
const PIPE_WAIT_TIMEOUT_MS: u32 = 200;

/// Blocking client-side handle to a Windows Named Pipe.
#[derive(Debug)]
pub struct NamedPipeStream {
    handle: HANDLE,
}

// SAFETY: A Windows file/pipe HANDLE is process-wide and safe to move between
// threads when uniquely owned (same invariant as `std::fs::File`).
unsafe impl Send for NamedPipeStream {}

impl NamedPipeStream {
    /// Connects to an existing named pipe such as `\\.\pipe\mio-daemon-v0`.
    ///
    /// Retries briefly via [`WaitNamedPipeW`] when all pipe instances are busy.
    pub fn connect(endpoint: &str) -> Result<Self, ClientError> {
        if endpoint.is_empty() || endpoint.contains('\0') || !endpoint.starts_with(r"\\.\pipe\") {
            return Err(ClientError::InvalidEndpoint(endpoint.to_owned()));
        }
        let name = HSTRING::from(endpoint);

        for attempt in 0..CONNECT_ATTEMPTS {
            // SAFETY: `name` is a valid NUL-terminated HSTRING that outlives the call.
            let result = unsafe {
                CreateFileW(
                    &name,
                    (GENERIC_READ | GENERIC_WRITE).0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    None,
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    None,
                )
            };

            match result {
                Ok(handle) => return Ok(Self { handle }),
                Err(err) if is_pipe_busy(&err) && attempt + 1 < CONNECT_ATTEMPTS => {
                    // SAFETY: `name` is a valid NUL-terminated HSTRING.
                    let _ = unsafe { WaitNamedPipeW(&name, PIPE_WAIT_TIMEOUT_MS) };
                }
                Err(err) => return Err(ClientError::Io(io_error(err))),
            }
        }

        Err(ClientError::Io(io::Error::other(
            "named pipe remained busy after retries",
        )))
    }

    /// Returns whether at least one byte is immediately readable without blocking.
    pub fn try_poll_available(&self) -> Result<bool, ClientError> {
        let mut available = 0u32;
        // SAFETY: `handle` is open and `available` is valid for writes.
        match unsafe { PeekNamedPipe(self.handle, None, 0, None, Some(&mut available), None) } {
            Ok(()) => Ok(available > 0),
            Err(err) if is_disconnect(&err) => Err(ClientError::Disconnected),
            Err(err) => Err(ClientError::Io(io_error(err))),
        }
    }
}

impl Read for NamedPipeStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let mut read = 0u32;
        // SAFETY: `handle` is open and `buf` is valid for writes of its length.
        match unsafe { ReadFile(self.handle, Some(buf), Some(&mut read), None) } {
            Ok(()) => Ok(read as usize),
            Err(err) if is_disconnect(&err) => Ok(0),
            Err(err) => Err(io_error(err)),
        }
    }
}

impl Write for NamedPipeStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let mut written = 0u32;
        // SAFETY: `handle` is open and `buf` is valid for reads of its length.
        match unsafe { WriteFile(self.handle, Some(buf), Some(&mut written), None) } {
            Ok(()) => Ok(written as usize),
            Err(err) => Err(io_error(err)),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl FrameStream for NamedPipeStream {
    fn try_poll_available(&self) -> Result<Option<bool>, ClientError> {
        NamedPipeStream::try_poll_available(self).map(Some)
    }
}

impl Drop for NamedPipeStream {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            // SAFETY: this handle is owned by `NamedPipeStream` and closed once.
            let _ = unsafe { CloseHandle(self.handle) };
        }
    }
}

fn is_pipe_busy(err: &windows::core::Error) -> bool {
    WIN32_ERROR::from_error(err) == Some(ERROR_PIPE_BUSY)
}

fn is_disconnect(err: &windows::core::Error) -> bool {
    let Some(code) = WIN32_ERROR::from_error(err) else {
        return false;
    };
    code == ERROR_BROKEN_PIPE || code == ERROR_PIPE_NOT_CONNECTED || code == ERROR_NO_DATA
}

fn io_error(err: windows::core::Error) -> io::Error {
    match WIN32_ERROR::from_error(&err) {
        Some(code) => io::Error::from_raw_os_error(code.0 as i32),
        None => io::Error::other(err.to_string()),
    }
}
