#![forbid(unsafe_code)]
//! Validation rules for cursor theme geometry and styling bounds.

use super::CursorTheme;
use crate::error::OverlayError;

impl CursorTheme {
    /// Validates polygon size, finite floats, and sensible styling bounds.
    pub fn validate(&self) -> Result<(), OverlayError> {
        if !(3..=64).contains(&self.points.len()) {
            return Err(OverlayError::Theme(format!(
                "theme '{}' must have 3..=64 polygon points, got {}",
                self.name,
                self.points.len()
            )));
        }
        if let Some((index, [x, y])) = self
            .points
            .iter()
            .copied()
            .enumerate()
            .find(|(_, [x, y])| !in_range(*x, -128.0, 128.0) || !in_range(*y, -128.0, 128.0))
        {
            return Err(OverlayError::Theme(format!(
                "theme '{}' point {index} ({x}, {y}) is non-finite or outside -128..=128",
                self.name
            )));
        }
        let opacity_ok = in_range(self.shadow.opacity, 0.0, 1.0)
            && in_range(self.yielded_alpha, 0.0, 1.0)
            && in_range(self.badge.opacity, 0.0, 1.0);
        if !opacity_ok {
            return Err(OverlayError::Theme(format!(
                "theme '{}' has opacity outside 0..=1",
                self.name
            )));
        }
        let shadow_ok =
            in_range(self.shadow.dx, -128.0, 128.0) && in_range(self.shadow.dy, -128.0, 128.0);
        let badge_ok = in_range(self.badge.offset_x, -128.0, 128.0)
            && in_range(self.badge.offset_y, -128.0, 128.0)
            && in_range(self.badge.height, 8.0, 48.0)
            && in_range(self.badge.corner_radius, 0.0, self.badge.height)
            && in_range(self.badge.border_width, 0.0, 8.0);
        let misc_ok = in_range(self.outline_width, 0.0, 8.0)
            && in_range(self.pressed_ring_radius, 0.0, 128.0);
        if !(shadow_ok && badge_ok && misc_ok) {
            return Err(OverlayError::Theme(format!(
                "theme '{}' has a non-finite or out-of-range style value",
                self.name
            )));
        }
        Ok(())
    }
}

fn in_range(value: f32, min: f32, max: f32) -> bool {
    value.is_finite() && (min..=max).contains(&value)
}
