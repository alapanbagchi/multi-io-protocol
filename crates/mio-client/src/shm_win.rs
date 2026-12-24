//! Windows lock-free SPSC shared-memory ring writer.
//!
//! All `unsafe` FFI and mapped-memory access is isolated in this module.

use std::mem::size_of;
use std::sync::atomic::{AtomicU32, Ordering};

use mio_proto::shm::{shm_ring_total_bytes, ShmInputRecord, ShmRingHeader};
use mio_proto::{ShmRingReady, SHM_MAGIC};
use windows::core::HSTRING;
use windows::Win32::Foundation::{CloseHandle, BOOL, HANDLE, WIN32_ERROR};
use windows::Win32::System::Memory::{
    MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, FILE_MAP_ALL_ACCESS,
    MEMORY_MAPPED_VIEW_ADDRESS,
};
use windows::Win32::System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE};

use crate::error::ClientError;

/// RAII producer handle for a daemon-created Windows shared-memory ring.
#[derive(Debug)]
pub struct ShmRingWriter {
    mapping: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    event: Option<HANDLE>,
    capacity: u32,
    header: *mut ShmRingHeader,
    records: *mut ShmInputRecord,
}

// SAFETY: the mapped ring is exclusively written by the owning producer thread
// after construction; raw pointers point into a stable OS mapping until Drop.
unsafe impl Send for ShmRingWriter {}

impl ShmRingWriter {
    /// Opens an existing shared-memory ring and validates its header.
    ///
    /// `signal_name` defaults to `format!("{shm_descriptor}-evt")`; the wake
    /// event is optional and a missing event does not fail opening the ring.
    pub fn open(
        shm_descriptor: &str,
        signal_name: Option<&str>,
        ring_bytes: u32,
    ) -> Result<Self, ClientError> {
        if shm_descriptor.is_empty() || shm_descriptor.contains('\0') {
            return Err(ClientError::InvalidEndpoint(shm_descriptor.to_owned()));
        }
        let mapping_name = HSTRING::from(shm_descriptor);
        // SAFETY: `mapping_name` is a valid NUL-terminated HSTRING for the call.
        let mapping =
            unsafe { OpenFileMappingW(FILE_MAP_ALL_ACCESS.0, BOOL::from(false), &mapping_name) }
                .map_err(|err| ClientError::Io(io_error(&err)))?;

        // SAFETY: `mapping` is a valid file-mapping handle opened above.
        let view =
            unsafe { MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, ring_bytes as usize) };
        if view.Value.is_null() {
            let error = std::io::Error::last_os_error();
            // SAFETY: `mapping` is valid and not yet owned by another handle.
            unsafe {
                let _ = CloseHandle(mapping);
            }
            return Err(ClientError::Io(error));
        }

        let base = view.Value.cast::<u8>();
        let mut writer = Self {
            mapping,
            view,
            event: None,
            capacity: 0,
            // SAFETY: page-aligned base pointer from `MapViewOfFile`.
            header: base.cast::<ShmRingHeader>(),
            records: std::ptr::null_mut(),
        };

        writer.validate(ring_bytes)?;

        let event_name = signal_name.map_or_else(|| format!("{shm_descriptor}-evt"), str::to_owned);
        if !event_name.contains('\0') {
            let event = HSTRING::from(event_name);
            // SAFETY: `event` is a valid NUL-terminated HSTRING; optional open.
            if let Ok(handle) = unsafe { OpenEventW(EVENT_MODIFY_STATE, BOOL::from(false), &event) }
            {
                writer.event = Some(handle);
            }
        }
        Ok(writer)
    }

    /// Opens a ring from a daemon `ShmRingReady` descriptor using the default
    /// wake-event naming convention.
    pub fn from_ready(ready: &ShmRingReady) -> Result<Self, ClientError> {
        Self::open(&ready.shm_descriptor, None, ready.ring_bytes)
    }

    /// Returns the validated ring capacity in records.
    #[must_use]
    pub fn capacity(&self) -> u32 {
        self.capacity
    }

    /// Attempts to append one record without blocking.
    ///
    /// Returns `false` when the ring is full; the producer may retry later.
    pub fn try_push(&self, record: &ShmInputRecord) -> bool {
        if self.capacity == 0 || self.records.is_null() {
            return false;
        }
        // SAFETY: `header` points to the mapped, 64-byte-aligned header;
        // producer owns `write_idx` and consumer publishes `read_idx`.
        let (read_atomic, write_atomic) = unsafe {
            (
                AtomicU32::from_ptr(std::ptr::addr_of_mut!((*self.header).read_idx)),
                AtomicU32::from_ptr(std::ptr::addr_of_mut!((*self.header).write_idx)),
            )
        };
        let write_idx = write_atomic.load(Ordering::Relaxed);
        let read_idx = read_atomic.load(Ordering::Acquire);
        if write_idx.wrapping_sub(read_idx) >= self.capacity {
            return false;
        }

        let slot = (write_idx & (self.capacity - 1)) as usize;
        // SAFETY: slot is within the validated `capacity` records; the record
        // is written before the Release store publishes the new write index.
        unsafe {
            std::ptr::write(self.records.add(slot), *record);
        }
        write_atomic.store(write_idx.wrapping_add(1), Ordering::Release);

        if let Some(event) = self.event {
            // SAFETY: event handle was opened successfully and is owned here.
            unsafe {
                let _ = SetEvent(event);
            }
        }
        true
    }

    fn validate(&mut self, ring_bytes: u32) -> Result<(), ClientError> {
        let header_bytes = size_of::<ShmRingHeader>();
        if (ring_bytes as usize) < header_bytes {
            return Err(invalid_ring("ring_bytes smaller than header"));
        }
        // SAFETY: `ring_bytes` covers the mapped header at `self.header`.
        // Use volatile field reads rather than creating a shared reference over
        // concurrently mutated shared memory.
        let (magic, version, capacity) = unsafe {
            (
                std::ptr::addr_of!((*self.header).magic).read_volatile(),
                std::ptr::addr_of!((*self.header).version).read_volatile(),
                std::ptr::addr_of!((*self.header).capacity).read_volatile(),
            )
        };
        if magic != SHM_MAGIC {
            return Err(invalid_ring("shared-memory ring magic mismatch"));
        }
        if version != 1 {
            return Err(invalid_ring("shared-memory ring version mismatch"));
        }
        if capacity == 0 || !capacity.is_power_of_two() {
            return Err(invalid_ring("ring capacity is not a power of two"));
        }
        let required = shm_ring_total_bytes(capacity)
            .ok_or_else(|| invalid_ring("ring byte size overflow"))?;
        if ring_bytes < required {
            return Err(invalid_ring("ring_bytes does not cover capacity"));
        }
        self.capacity = capacity;
        // SAFETY: validated `ring_bytes` includes the 64-byte header plus all
        // `capacity` 64-byte records starting at offset 64.
        self.records = unsafe {
            self.view
                .Value
                .cast::<u8>()
                .add(header_bytes)
                .cast::<ShmInputRecord>()
        };
        Ok(())
    }
}

impl Drop for ShmRingWriter {
    fn drop(&mut self) {
        if !self.view.Value.is_null() {
            // SAFETY: `view` came from `MapViewOfFile` and is unmapped once.
            unsafe {
                let _ = UnmapViewOfFile(self.view);
            }
            self.view = MEMORY_MAPPED_VIEW_ADDRESS {
                Value: std::ptr::null_mut(),
            };
        }
        if let Some(event) = self.event.take() {
            if !event.is_invalid() {
                // SAFETY: `event` was opened by this writer and closed once.
                unsafe {
                    let _ = CloseHandle(event);
                }
            }
        }
        if !self.mapping.is_invalid() {
            // SAFETY: `mapping` was opened by this writer and closed once.
            unsafe {
                let _ = CloseHandle(self.mapping);
            }
        }
    }
}

fn invalid_ring(message: &str) -> ClientError {
    ClientError::UnexpectedResponse(message.to_owned())
}

fn io_error(err: &windows::core::Error) -> std::io::Error {
    match WIN32_ERROR::from_error(err) {
        Some(code) => std::io::Error::from_raw_os_error(code.0 as i32),
        None => std::io::Error::other(err.to_string()),
    }
}
