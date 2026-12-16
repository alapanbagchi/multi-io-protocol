//! Best-effort cleanup helpers for demo overlay seats.

use anyhow::Result;
use mio_client::MioClient;

use crate::commands::overlay::DemoSeat;

/// Destroys every demo seat, returning the first failure after trying all seats.
pub(super) fn destroy_demo_seats(client: &mut MioClient, seats: &[DemoSeat]) -> Result<()> {
    let mut first_error = None;
    for seat in seats {
        let seat_id = seat.seat_id;
        match client.destroy_seat(seat_id) {
            Ok(()) => println!("Destroyed seat {seat_id}"),
            Err(err) => {
                println!("Failed to destroy seat {seat_id}: {err}");
                if first_error.is_none() {
                    first_error = Some(
                        anyhow::Error::from(err)
                            .context(format!("failed to destroy seat {seat_id}")),
                    );
                }
            }
        }
    }
    match first_error {
        Some(err) => Err(err),
        None => Ok(()),
    }
}

/// Logs and ignores seat destruction failures during error unwinding.
pub(super) fn destroy_best_effort(client: &mut MioClient, seats: &[DemoSeat]) {
    for seat in seats {
        if let Err(err) = client.destroy_seat(seat.seat_id) {
            tracing::warn!(seat_id = seat.seat_id, error = %err, "failed to clean up demo seat");
        }
    }
}
