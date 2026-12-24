#![forbid(unsafe_code)]
//! Core MIO session, seat, lease, arbitration, dead-man release, and policy engine.

pub mod arbitrator;
pub mod audit;
pub mod backend;
pub mod broker;
pub mod dead_man;
pub mod error;
pub mod lease;
pub mod policy;
pub mod rate_limit;
pub mod region_lock;
pub mod seat;
pub mod session;

pub use arbitrator::{ArbitratorConfig, HumanArbitrator};
pub use audit::{summarize_ops, AuditEntry, AuditLog};
pub use backend::{
    BoundTarget, DispatchContext, DispatchOutcome, NoopOverlaySink, OverlayAnnotation, OverlaySink,
    PlatformBackend, TargetProbe, TargetSecurityInfo,
};
pub use broker::{Broker, BrokerConfig, OutgoingMessage};
pub use dead_man::DeadManTracker;
pub use error::{BackendError, CoreError};
pub use lease::{LeaseAcquireResult, LeaseConflict, LeaseManager};
pub use policy::{PolicyConfig, PolicyGuard};
pub use rate_limit::{RateLimitConfig, SeatRateLimiter};
pub use region_lock::{rects_overlap, RegionLockEntry, RegionLockManager};
pub use seat::{SeatInit, SeatLifecycle, SeatState};
pub use session::SessionState;
