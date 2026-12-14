//! Target resolution and point-probe helpers for [`super::WindowsBackend`].

use mio_core::{BackendError, BoundTarget, PlatformBackend, TargetProbe};
use mio_proto::{DeliveryTier, Region, TargetKind, SHARED_DESKTOP_WORKSPACE_ID};
use windows::Win32::Foundation::HWND;

use crate::monitors::region_to_physical;
use crate::policy_probe::{probe_hwnd_security, probe_pid_security, security_blocked};
use crate::raii::{hwnd_to_u64, u64_to_hwnd};
use crate::windows::{
    find_window_for_pid, is_window, process_name_for_pid, window_from_physical_point, window_pid,
};

use super::WindowsBackend;

impl WindowsBackend {
    pub(super) fn probe_hwnd(&self, hwnd: HWND) -> TargetProbe {
        let security = probe_hwnd_security(hwnd);
        let blocked = security_blocked(&security);
        TargetProbe {
            target: BoundTarget {
                kind: TargetKind::WindowId,
                window_id: Some(hwnd_to_u64(hwnd)),
                pid: window_pid(hwnd),
                cdp_url: None,
            },
            security,
            suggested_tier: if blocked {
                DeliveryTier::BlockedByPolicy
            } else {
                DeliveryTier::SemanticDirect
            },
            capabilities: if blocked {
                0
            } else {
                self.daemon_capabilities()
            },
        }
    }

    pub(super) fn resolve_keyboard_hwnd(
        &self,
        bound_hwnd: Option<HWND>,
        regions: &[Region],
        region_id: u32,
        x: f32,
        y: f32,
    ) -> Option<HWND> {
        bound_hwnd.or_else(|| {
            region_to_physical(regions, region_id, x, y)
                .and_then(|(px, py)| window_from_physical_point(px, py))
        })
    }

    pub(super) fn resolve_target_impl(
        &self,
        workspace_id: u32,
        kind: TargetKind,
        target_ref: &[u8],
    ) -> Result<TargetProbe, BackendError> {
        if workspace_id != SHARED_DESKTOP_WORKSPACE_ID {
            return Err(BackendError::NotFound(format!("workspace {workspace_id}")));
        }
        match kind {
            TargetKind::None => Ok(TargetProbe {
                target: BoundTarget::workspace_wide(),
                security: Default::default(),
                suggested_tier: DeliveryTier::SyntheticPointer,
                capabilities: self.daemon_capabilities(),
            }),
            TargetKind::WindowId => {
                let raw = parse_u64_ref(target_ref).ok_or_else(|| {
                    BackendError::Unsupported("invalid WindowId target reference".to_owned())
                })?;
                let hwnd = u64_to_hwnd(raw)
                    .filter(|hwnd| is_window(*hwnd))
                    .ok_or_else(|| BackendError::NotFound(format!("window {raw}")))?;
                Ok(self.probe_hwnd(hwnd))
            }
            TargetKind::Pid => self.resolve_pid(target_ref),
            TargetKind::CdpEndpoint => self.resolve_cdp(target_ref),
        }
    }

    fn resolve_pid(&self, target_ref: &[u8]) -> Result<TargetProbe, BackendError> {
        let pid = parse_u32_ref(target_ref)
            .ok_or_else(|| BackendError::Unsupported("invalid Pid target reference".to_owned()))?;
        if pid == 0 || process_name_for_pid(pid).is_none() {
            return Err(BackendError::NotFound(format!("pid {pid}")));
        }
        if let Some(hwnd) = find_window_for_pid(pid) {
            let mut probe = self.probe_hwnd(hwnd);
            probe.target.kind = TargetKind::Pid;
            probe.target.pid = Some(pid);
            return Ok(probe);
        }
        let security = probe_pid_security(pid);
        let blocked = security_blocked(&security);
        Ok(TargetProbe {
            target: BoundTarget {
                kind: TargetKind::Pid,
                window_id: None,
                pid: Some(pid),
                cdp_url: None,
            },
            security,
            suggested_tier: if blocked {
                DeliveryTier::BlockedByPolicy
            } else {
                DeliveryTier::SyntheticPointer
            },
            capabilities: if blocked {
                0
            } else {
                self.daemon_capabilities()
            },
        })
    }

    fn resolve_cdp(&self, target_ref: &[u8]) -> Result<TargetProbe, BackendError> {
        let url = std::str::from_utf8(target_ref)
            .map_err(|_| BackendError::Unsupported("CDP endpoint is not valid UTF-8".to_owned()))?
            .trim();
        if !url.starts_with("ws://") && !url.starts_with("wss://") {
            return Err(BackendError::Unsupported(format!(
                "invalid CDP endpoint: {url}"
            )));
        }
        if !is_loopback_cdp_url(url) {
            return Err(BackendError::Unsupported(
                "CDP endpoint must target loopback (127.0.0.1, [::1], or localhost)".to_owned(),
            ));
        }
        Ok(TargetProbe {
            target: BoundTarget {
                kind: TargetKind::CdpEndpoint,
                window_id: None,
                pid: None,
                cdp_url: Some(url.to_owned()),
            },
            security: Default::default(),
            suggested_tier: DeliveryTier::SemanticDirect,
            capabilities: self.daemon_capabilities(),
        })
    }
}

fn is_loopback_cdp_url(url: &str) -> bool {
    let Some(rest) = url
        .strip_prefix("ws://")
        .or_else(|| url.strip_prefix("wss://"))
    else {
        return false;
    };
    let (authority, _path) = match rest.split_once('/') {
        Some((authority, path)) => (authority, Some(path)),
        None => (rest, None),
    };
    if authority.is_empty() || authority.contains(['@', '?', '#']) {
        return false;
    }
    if let Some(after) = authority.strip_prefix('[') {
        return after
            .strip_prefix("::1]")
            .is_some_and(|tail| tail.is_empty() || tail.strip_prefix(':').is_some_and(valid_port));
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    (host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1") && port.is_none_or(valid_port)
}

fn valid_port(port: &str) -> bool {
    !port.is_empty()
        && port.bytes().all(|byte| byte.is_ascii_digit())
        && port.parse::<u16>().is_ok_and(|value| value > 0)
}

fn parse_u64_ref(bytes: &[u8]) -> Option<u64> {
    if bytes.is_empty() {
        return None;
    }
    if let Ok(array) = <[u8; 8]>::try_from(bytes) {
        return Some(u64::from_le_bytes(array));
    }
    if bytes.iter().all(|b| b.is_ascii_digit()) {
        return std::str::from_utf8(bytes).ok()?.parse().ok();
    }
    std::str::from_utf8(bytes).ok()?.trim().parse().ok()
}

fn parse_u32_ref(bytes: &[u8]) -> Option<u32> {
    if bytes.is_empty() {
        return None;
    }
    if let Ok(array) = <[u8; 4]>::try_from(bytes) {
        return Some(u32::from_le_bytes(array));
    }
    if bytes.iter().all(|b| b.is_ascii_digit()) {
        return std::str::from_utf8(bytes).ok()?.parse().ok();
    }
    std::str::from_utf8(bytes).ok()?.trim().parse().ok()
}
