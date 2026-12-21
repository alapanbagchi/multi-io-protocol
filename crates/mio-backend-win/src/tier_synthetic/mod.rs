//! Tier 3 synthetic multi-pointer injection and targeted window messages.

#![cfg(windows)]

mod bound_buttons;
mod clipboard_paste;
mod manager;
mod messages;
mod mouse_msg;
mod pen;
mod state;
mod touch;

pub(crate) use manager::SyntheticPointerManager;
pub(crate) use messages::{post_key_to_hwnd, post_mouse_wheel_to_hwnd, post_text_commit_with_hint};
pub(crate) use mouse_msg::{button_mk_mask, post_mouse_button_to_hwnd, post_mouse_move_to_hwnd};
