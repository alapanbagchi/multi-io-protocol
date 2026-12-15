//! Commands and helpers shared by the daemon's broker runtime.

use std::sync::OnceLock;
use std::time::Instant;

use mio_core::OutgoingMessage;
use mio_proto::{Hello, Message};
use tokio::sync::{mpsc, oneshot};

/// Reply sent when `Broker::register_session` rejects a session.
pub(crate) type RegisterReply = Result<u32, OutgoingMessage>;

/// Returns a process-monotonic timestamp in nanoseconds.
pub(crate) fn now_ns() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(Instant::now);
    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

/// Commands sent from IPC connection tasks to the broker event loop.
#[derive(Debug)]
pub(crate) enum BrokerCommand {
    /// Registers a session after a successful `Hello` handshake.
    RegisterSession {
        req_seq: u32,
        hello: Hello,
        tx: mpsc::UnboundedSender<OutgoingMessage>,
        reply: oneshot::Sender<RegisterReply>,
    },
    /// Dispatches one protocol message from a registered session.
    ClientMessage {
        session_id: u32,
        req_seq: u32,
        message: Message,
    },
    /// Tears down a session after its connection closed.
    ClientDisconnected { session_id: u32 },
}
