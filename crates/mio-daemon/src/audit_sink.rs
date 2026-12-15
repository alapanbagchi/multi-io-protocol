//! Rotating JSON Lines sink streaming `AuditEntry` records to disk.

use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use mio_core::AuditEntry;
use serde::Serialize;

/// Maximum size of `audit.jsonl` before rotating to `audit.jsonl.1`.
pub const MAX_AUDIT_BYTES: u64 = 5 * 1024 * 1024;

/// Append-only JSONL audit sink with single-backup rotation.
#[derive(Debug)]
pub struct AuditFileSink {
    path: PathBuf,
    last_flushed_index: usize,
    last_flushed_ts: Option<u64>,
}

#[derive(Serialize)]
struct AuditLine<'a> {
    ts: u64,
    session: u32,
    seat: u32,
    target: &'a str,
    tier: u8,
    ops: &'a str,
}

impl AuditFileSink {
    /// Creates a sink writing JSON lines to `path`.
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            last_flushed_index: 0,
            last_flushed_ts: None,
        }
    }

    /// Returns the configured audit log path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Writes entries not yet flushed, rotating once the file exceeds 5 MiB.
    pub fn flush(&mut self, entries: &[AuditEntry]) -> io::Result<usize> {
        let contiguous = self.last_flushed_index <= entries.len()
            && match self.last_flushed_ts {
                Some(ts) => entries
                    .get(self.last_flushed_index.saturating_sub(1))
                    .is_some_and(|entry| entry.timestamp_ns == ts),
                None => self.last_flushed_index == 0,
            };
        if !contiguous {
            self.last_flushed_index = 0;
            self.last_flushed_ts = None;
        }
        let pending = &entries[self.last_flushed_index..];
        if pending.is_empty() {
            return Ok(0);
        }
        self.rotate_if_full()?;
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        let mut count = 0usize;
        for entry in pending {
            let line = encode_line(entry)?;
            file.write_all(line.as_bytes())?;
            file.write_all(b"\n")?;
            count += 1;
        }
        file.flush()?;
        self.last_flushed_index = entries.len();
        self.last_flushed_ts = entries.last().map(|entry| entry.timestamp_ns);
        self.rotate_if_full()?;
        Ok(count)
    }

    fn rotate_if_full(&self) -> io::Result<()> {
        let Ok(metadata) = fs::metadata(&self.path) else {
            return Ok(());
        };
        if metadata.len() < MAX_AUDIT_BYTES {
            return Ok(());
        }
        let mut rotated = OsString::from(self.path.as_os_str());
        rotated.push(".1");
        let rotated = PathBuf::from(rotated);
        if rotated.exists() {
            fs::remove_file(&rotated)?;
        }
        fs::rename(&self.path, rotated)
    }
}

fn encode_line(entry: &AuditEntry) -> io::Result<String> {
    let line = AuditLine {
        ts: entry.timestamp_ns,
        session: entry.session_id,
        seat: entry.seat_id,
        target: &entry.target_app,
        tier: entry.delivery_tier.as_u8(),
        ops: &entry.op_summary,
    };
    serde_json::to_string(&line).map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use mio_proto::DeliveryTier;

    use super::*;

    fn entry(ts: u64, ops: &str) -> AuditEntry {
        AuditEntry {
            timestamp_ns: ts,
            session_id: 1,
            seat_id: 2,
            target_app: "window:42".to_owned(),
            delivery_tier: DeliveryTier::SyntheticPointer,
            op_summary: ops.to_owned(),
        }
    }

    #[test]
    fn flushes_only_new_entries_as_json_lines() {
        let mut path = std::env::temp_dir();
        path.push(format!("mio-audit-test-{}.jsonl", std::process::id()));
        let _ = fs::remove_file(&path);
        let mut sink = AuditFileSink::new(&path);
        let entries = vec![entry(1, "Ping"), entry(2, "TextCommit(redacted)")];
        assert_eq!(sink.flush(&entries).expect("first flush"), 2);
        assert_eq!(sink.flush(&entries).expect("second flush"), 0);
        let text = fs::read_to_string(&path).expect("read audit log");
        let _ = fs::remove_file(&path);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        let parsed: serde_json::Value = serde_json::from_str(lines[0]).expect("valid json line");
        assert_eq!(parsed["ts"], 1);
        assert_eq!(parsed["tier"], 3);
        assert_eq!(parsed["ops"], "Ping");
    }
}
