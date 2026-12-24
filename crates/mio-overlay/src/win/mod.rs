//! Windows overlay renderer thread and RAII overlay window/graphics helpers.

mod annotation_paint;
mod badge_paint;
mod draw;
mod events;
mod geometry;
mod gpu;
mod paint;
mod text_format;
mod theme_paint;
mod trail_paint;
mod virtual_desktop;
mod window;
mod window_proc;

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Instant;

use draw::OverlayDraw;
use events::{
    current_thread_id, drain_pending_redraws, post_quit, post_redraw, wait_for_event, WindowEvent,
};
use window::OverlayWindow;

use crate::error::OverlayError;
use crate::renderer::OverlayRenderer;
use crate::state::OverlayStateStore;

/// Windows overlay renderer backed by a dedicated 60 Hz message-loop thread.
#[derive(Debug)]
pub struct WindowsOverlayRenderer {
    state: Arc<OverlayStateStore>,
    thread: Option<JoinHandle<()>>,
    thread_id: Arc<AtomicU32>,
    redraw_pending: Arc<AtomicBool>,
    capture_excluded: Arc<AtomicBool>,
}

impl WindowsOverlayRenderer {
    /// Creates a stopped renderer publishing snapshots from `state`.
    #[must_use]
    pub fn new(state: Arc<OverlayStateStore>) -> Self {
        Self {
            state,
            thread: None,
            thread_id: Arc::new(AtomicU32::new(0)),
            redraw_pending: Arc::new(AtomicBool::new(false)),
            capture_excluded: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl OverlayRenderer for WindowsOverlayRenderer {
    fn start(&mut self) -> Result<(), OverlayError> {
        if self.thread.is_some() {
            return Ok(());
        }
        let state = Arc::clone(&self.state);
        let thread_id = Arc::clone(&self.thread_id);
        let redraw_pending = Arc::clone(&self.redraw_pending);
        let capture_excluded = Arc::clone(&self.capture_excluded);
        let (tx, rx) = mpsc::sync_channel(1);
        let handle = thread::Builder::new()
            .name("mio-overlay".into())
            .spawn(move || {
                run_overlay_thread(state, thread_id, redraw_pending, capture_excluded, tx)
            })
            .map_err(|e| OverlayError::Thread(format!("spawn overlay thread failed: {e}")))?;

        match rx.recv() {
            Ok(Ok(())) => {
                self.thread = Some(handle);
                Ok(())
            }
            Ok(Err(error)) => {
                let _ = handle.join();
                Err(error)
            }
            Err(_) => {
                let _ = handle.join();
                Err(OverlayError::Thread(
                    "overlay thread exited before reporting startup".into(),
                ))
            }
        }
    }

    fn request_redraw(&self) {
        let thread_id = self.thread_id.load(Ordering::SeqCst);
        if thread_id == 0 || self.redraw_pending.swap(true, Ordering::AcqRel) {
            return;
        }
        if !post_redraw(thread_id) {
            self.redraw_pending.store(false, Ordering::Release);
        }
    }

    fn is_capture_excluded(&self) -> bool {
        self.capture_excluded.load(Ordering::SeqCst)
    }

    fn shutdown(&mut self) {
        let Some(handle) = self.thread.take() else {
            return;
        };
        let thread_id = self.thread_id.swap(0, Ordering::SeqCst);
        if thread_id != 0 && !post_quit(thread_id) {
            tracing::warn!(thread_id, "failed to post WM_QUIT to overlay render thread");
        }
        if handle.join().is_err() {
            tracing::warn!("overlay render thread panicked");
        }
        self.redraw_pending.store(false, Ordering::Release);
        self.capture_excluded.store(false, Ordering::SeqCst);
    }
}

impl Drop for WindowsOverlayRenderer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn run_overlay_thread(
    state: Arc<OverlayStateStore>,
    thread_id: Arc<AtomicU32>,
    redraw_pending: Arc<AtomicBool>,
    capture_excluded: Arc<AtomicBool>,
    startup_tx: SyncSender<Result<(), OverlayError>>,
) {
    let mut window = match OverlayWindow::create() {
        Ok(window) => window,
        Err(error) => {
            let _ = startup_tx.send(Err(error));
            return;
        }
    };
    thread_id.store(current_thread_id(), Ordering::SeqCst);

    let mut draw = OverlayDraw::new(
        window.hwnd(),
        window.width(),
        window.height(),
        window.origin_x(),
        window.origin_y(),
    );
    let initial = state.snapshot();
    let excluded = window.apply_capture_exclusion(initial.exclude_from_capture);
    capture_excluded.store(excluded, Ordering::SeqCst);

    if startup_tx.send(Ok(())).is_err() {
        return;
    }

    let mut last_generation = u64::MAX;
    let mut force_redraw = true;
    while let Some(event) = wait_for_event() {
        match event {
            WindowEvent::Redraw => force_redraw = true,
            WindowEvent::DisplayChange => {
                if window.sync_virtual_desktop_bounds() {
                    draw.resize(
                        window.hwnd(),
                        window.width(),
                        window.height(),
                        window.origin_x(),
                        window.origin_y(),
                    );
                }
                force_redraw = true;
            }
            WindowEvent::Tick => {
                if state.has_active_animations() {
                    force_redraw = true;
                }
            }
        }
        let pruned = state.prune_expired(Instant::now());
        let generation = state.generation();
        if !force_redraw && pruned == 0 && generation == last_generation {
            continue;
        }
        drain_pending_redraws();
        redraw_pending.store(false, Ordering::Release);
        let snapshot = state.snapshot();
        let excluded = window.apply_capture_exclusion(snapshot.exclude_from_capture);
        capture_excluded.store(excluded, Ordering::SeqCst);
        draw.render(&snapshot);
        last_generation = snapshot.generation;
        force_redraw = false;
    }

    thread_id.store(0, Ordering::SeqCst);
    capture_excluded.store(false, Ordering::SeqCst);
}
