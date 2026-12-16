//! Human-readable enum labels mirrored beside numeric protocol fields.

use mio_proto::{
    DeliveryTier, ErrorCode, HumanActivityKind, PolicyReason, TierChangeReason, YieldReason,
};

/// Returns a stable label for a wire status/error code.
#[must_use]
pub fn status_name(status: u16) -> &'static str {
    match ErrorCode::from_u16(status) {
        Some(ErrorCode::Ok) => "ok",
        Some(ErrorCode::VersionMismatch) => "version_mismatch",
        Some(ErrorCode::Unauthorized) => "unauthorized",
        Some(ErrorCode::InvalidPayload) => "invalid_payload",
        Some(ErrorCode::UnknownHandle) => "unknown_handle",
        Some(ErrorCode::CapabilityUnsupported) => "capability_unsupported",
        Some(ErrorCode::PolicyBlocked) => "policy_blocked",
        Some(ErrorCode::SeatYielded) => "seat_yielded",
        Some(ErrorCode::LeaseContested) => "lease_contested",
        Some(ErrorCode::RateLimited) => "rate_limited",
        Some(ErrorCode::BackendFault) => "backend_fault",
        None => "unknown",
    }
}

/// Returns a snake_case label for a [`DeliveryTier`].
#[must_use]
pub fn delivery_tier_name(tier: DeliveryTier) -> &'static str {
    match tier {
        DeliveryTier::NativeMultiSeat => "native_multi_seat",
        DeliveryTier::SemanticDirect => "semantic_direct",
        DeliveryTier::SyntheticPointer => "synthetic_pointer",
        DeliveryTier::CooperativeSerialized => "cooperative_serialized",
        DeliveryTier::BlockedByPolicy => "blocked_by_policy",
    }
}

/// Returns a label for a human activity kind.
#[must_use]
pub fn human_activity_kind_name(kind: HumanActivityKind) -> &'static str {
    match kind {
        HumanActivityKind::Pointer => "pointer",
        HumanActivityKind::Keyboard => "keyboard",
    }
}

/// Returns a label for a seat yield reason.
#[must_use]
pub fn yield_reason_name(reason: YieldReason) -> &'static str {
    match reason {
        YieldReason::HumanPreempt => "human_preempt",
        YieldReason::UserHotkey => "user_hotkey",
        YieldReason::LeaseRevoked => "lease_revoked",
    }
}

/// Returns a label for a delivery tier change reason.
#[must_use]
pub fn tier_change_reason_name(reason: TierChangeReason) -> &'static str {
    match reason {
        TierChangeReason::TargetBound => "target_bound",
        TierChangeReason::HoverChanged => "hover_changed",
        TierChangeReason::FallbackActivated => "fallback_activated",
        TierChangeReason::PolicyEnforced => "policy_enforced",
    }
}

/// Returns a label for a policy block reason.
#[must_use]
pub fn policy_reason_name(reason: PolicyReason) -> &'static str {
    match reason {
        PolicyReason::ProtectedProcess => "protected_process",
        PolicyReason::ElevatedUipi => "elevated_uipi",
        PolicyReason::FullscreenExclusive => "fullscreen_exclusive",
        PolicyReason::SensitiveApp => "sensitive_app",
        PolicyReason::UserDenylist => "user_denylist",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_match_protocol_enums() {
        assert_eq!(status_name(0), "ok");
        assert_eq!(status_name(6), "policy_blocked");
        assert_eq!(status_name(999), "unknown");
        assert_eq!(
            delivery_tier_name(DeliveryTier::CooperativeSerialized),
            "cooperative_serialized"
        );
        assert_eq!(
            human_activity_kind_name(HumanActivityKind::Keyboard),
            "keyboard"
        );
        assert_eq!(
            yield_reason_name(YieldReason::HumanPreempt),
            "human_preempt"
        );
        assert_eq!(
            tier_change_reason_name(TierChangeReason::TargetBound),
            "target_bound"
        );
        assert_eq!(
            policy_reason_name(PolicyReason::ProtectedProcess),
            "protected_process"
        );
    }
}
