#![no_main]
//! Fuzz the SubmitFrame payload decoder for frame-invariant violations.

use libfuzzer_sys::fuzz_target;
use mio_proto::{decode_message, InputOp, Message, MAX_OPS_PER_FRAME, OP_SUBMIT_FRAME};

fuzz_target!(|data: &[u8]| {
    let Ok(message) = decode_message(OP_SUBMIT_FRAME, data) else {
        return;
    };
    let Message::SubmitFrame(submit) = message else {
        unreachable!("OP_SUBMIT_FRAME must decode to Message::SubmitFrame");
    };
    let frame = submit.frame;

    assert!(
        frame.ops.len() <= MAX_OPS_PER_FRAME,
        "decoded frame has {} ops, exceeding MAX_OPS_PER_FRAME ({MAX_OPS_PER_FRAME})",
        frame.ops.len()
    );

    for op in &frame.ops {
        check_finite_floats(op);
    }

    // Decoded frames must always satisfy the canonical validation invariants.
    frame
        .validate()
        .expect("decoded InputFrame must pass validate()");
});

fn check_finite_floats(op: &InputOp) {
    match op {
        InputOp::PointerMoveAbs { x, y, .. } => assert_finite(&[*x, *y]),
        InputOp::PointerMoveRel { dx, dy } => assert_finite(&[*dx, *dy]),
        InputOp::PointerScroll { dx, dy, .. } => assert_finite(&[*dx, *dy]),
        InputOp::TouchContact { x, y, .. } => assert_finite(&[*x, *y]),
        InputOp::OverlayAnnotate { x, y, w, h, .. } => assert_finite(&[*x, *y, *w, *h]),
        InputOp::PointerButton { .. }
        | InputOp::KeyEvent { .. }
        | InputOp::TextCommit { .. }
        | InputOp::SemanticAction { .. } => {}
    }
}

fn assert_finite(values: &[f32]) {
    assert!(
        values.iter().all(|value| value.is_finite()),
        "decoded InputFrame contains a non-finite float"
    );
}
