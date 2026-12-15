//! RAII Windows Named Pipe DACL restricted to the current user SID.
//!
//! All `unsafe` Windows security descriptor and Named Pipe creation calls in
//! the daemon live in this module.

#![deny(unsafe_op_in_unsafe_fn)]

use std::ffi::c_void;
use std::io;
use std::mem::size_of;
use std::ptr;

use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, LocalFree, BOOL, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
};
use windows::Win32::Security::{
    GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
    TOKEN_USER,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// Owns the SDDL security descriptor and `SECURITY_ATTRIBUTES` for a pipe DACL.
#[derive(Debug)]
pub(crate) struct PipeSecurityDescriptor {
    descriptor: PSECURITY_DESCRIPTOR,
    attributes: SECURITY_ATTRIBUTES,
}

impl PipeSecurityDescriptor {
    /// Builds a DACL granting full access to the current process user only.
    pub(crate) fn for_current_user() -> io::Result<Self> {
        let user_sid = current_user_sid()?;
        let sddl = format!("D:(A;;GA;;;{user_sid})\0");
        let wide: Vec<u16> = sddl.encode_utf16().collect();

        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: `wide` is NUL-terminated and lives for the duration of the call;
        // `descriptor` is a valid out pointer owned by us until freed in `Drop`.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(wide.as_ptr()),
                1,
                &mut descriptor,
                None,
            )
        }
        .map_err(|err| win_error("ConvertStringSecurityDescriptorToSecurityDescriptorW", err))?;

        let attributes = SECURITY_ATTRIBUTES {
            nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>())
                .map_err(|_| io::Error::other("SECURITY_ATTRIBUTES too large"))?,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: BOOL(0),
        };
        tracing::debug!(%user_sid, "restricted named pipe DACL to current user");
        Ok(Self {
            descriptor,
            attributes,
        })
    }

    /// Returns a mutable pointer to the embedded `SECURITY_ATTRIBUTES`.
    fn attributes_mut_ptr(&mut self) -> *mut c_void {
        ptr::addr_of_mut!(self.attributes).cast()
    }
}

impl Drop for PipeSecurityDescriptor {
    fn drop(&mut self) {
        if !self.descriptor.is_invalid() {
            // SAFETY: `descriptor` was allocated by
            // ConvertStringSecurityDescriptorToSecurityDescriptorW and is freed once.
            unsafe {
                let _ = LocalFree(HLOCAL(self.descriptor.0));
            }
            self.descriptor = PSECURITY_DESCRIPTOR::default();
        }
    }
}

/// Creates a Named Pipe server instance with a current-user-only DACL.
pub(crate) fn create_secure_pipe_server(
    pipe_name: &str,
    first_instance: bool,
) -> io::Result<NamedPipeServer> {
    let mut security = PipeSecurityDescriptor::for_current_user()?;
    let mut options = ServerOptions::new();
    options.first_pipe_instance(first_instance);
    options.reject_remote_clients(true);
    let attrs = security.attributes_mut_ptr();
    // SAFETY: `attrs` points to a live SECURITY_ATTRIBUTES structure that
    // remains valid for the entire CreateNamedPipeW call.
    unsafe { options.create_with_security_attributes_raw(pipe_name, attrs) }
}

/// Returns the string SID (`S-1-...`) of the current process token user.
fn current_user_sid() -> io::Result<String> {
    let mut token = HANDLE::default();
    // SAFETY: `GetCurrentProcess` returns a pseudo-handle; `token` is written on success.
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)
            .map_err(|err| win_error("OpenProcessToken", err))?;
    }
    let token = TokenHandle(token);

    let mut needed = 0u32;
    // SAFETY: A zero-length query is the documented way to discover buffer size.
    let _ = unsafe { GetTokenInformation(token.0, TokenUser, None, 0, &mut needed) };
    if needed == 0 {
        return Err(io::Error::other(
            "GetTokenInformation returned an empty TokenUser size",
        ));
    }

    let words = (needed as usize).div_ceil(size_of::<usize>());
    let mut buffer = vec![0usize; words];
    // SAFETY: `buffer` provides `needed` bytes of writable, pointer-aligned
    // storage; `needed` is updated with the bytes consumed.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            needed,
            &mut needed,
        )
        .map_err(|err| win_error("GetTokenInformation", err))?;
    }

    // SAFETY: On success the buffer starts with a properly aligned TOKEN_USER.
    let token_user = unsafe { &*buffer.as_ptr().cast::<TOKEN_USER>() };
    sid_to_string(token_user.User.Sid)
}

/// Converts a SID pointer into its string form and frees the Windows allocation.
fn sid_to_string(sid: windows::Win32::Security::PSID) -> io::Result<String> {
    let mut raw = PWSTR::null();
    // SAFETY: `sid` is valid while the token buffer lives; `raw` receives a
    // LocalAlloc-owned UTF-16 string on success.
    unsafe { ConvertSidToStringSidW(sid, &mut raw) }
        .map_err(|err| win_error("ConvertSidToStringSidW", err))?;

    // SAFETY: `raw` is a valid NUL-terminated UTF-16 string owned by us.
    let text = unsafe { raw.to_string() };
    // SAFETY: The allocation came from ConvertSidToStringSidW and is freed once.
    unsafe {
        let _ = LocalFree(HLOCAL(raw.0.cast()));
    }
    text.map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))
}

/// RAII wrapper closing an opened process token handle.
#[derive(Debug)]
struct TokenHandle(HANDLE);

impl Drop for TokenHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: This handle was opened by OpenProcessToken and is closed once.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// Formats a `windows` error with a descriptive prefix.
fn win_error(context: &str, err: windows::core::Error) -> io::Error {
    io::Error::other(format!("{context} failed: {err}"))
}
