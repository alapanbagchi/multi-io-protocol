//! Client event draining and logging helpers.

use anyhow::{Context, Result};
use mio_client::MioClient;
use mio_proto::Message;

pub(crate) fn drain_events(client: &mut MioClient) -> Result<()> {
    loop {
        let event = client
            .poll_event(0)
            .context("failed to poll daemon events")?;
        let Some(message) = event else {
            break;
        };
        log_event(message);
    }
    Ok(())
}

fn log_event(message: Message) {
    match message {
        Message::HumanActivity(a) => println!(
            "EVENT HumanActivity workspace={} kind={:?} region={} pos=({:.2}, {:.2})",
            a.workspace_id, a.kind, a.region_id, a.x, a.y
        ),
        Message::SeatYield(e) => println!(
            "EVENT SeatYield seat={} reason={:?} resume_after_ms={}",
            e.seat_id, e.reason, e.resume_after_ms
        ),
        Message::SeatResume(e) => println!("EVENT SeatResume seat={}", e.seat_id),
        Message::DeliveryTierChanged(e) => println!(
            "EVENT DeliveryTierChanged seat={} window=0x{:016X} tier={:?} reason={:?}",
            e.seat_id, e.window_id, e.new_tier, e.reason
        ),
        Message::PolicyBlocked(e) => println!(
            "EVENT PolicyBlocked seat={} window=0x{:016X} reason={:?}",
            e.seat_id, e.window_id, e.policy_reason
        ),
        Message::EmergencyStop => println!("EVENT EmergencyStop"),
        _ => {}
    }
}
