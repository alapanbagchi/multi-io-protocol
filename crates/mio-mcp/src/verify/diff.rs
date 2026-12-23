//! Pure UIA diff helpers for verification snapshots.

use mio_proto::UiElementInfo;
use serde_json::{json, Value};

/// Computes signature-based UI additions/removals for two snapshot element lists.
#[must_use]
pub fn diff_ui_elements(
    before: &[(String, UiElementInfo)],
    after: &[(String, UiElementInfo)],
) -> Value {
    let added: Vec<&(String, UiElementInfo)> = after
        .iter()
        .filter(|(signature, _)| !before.iter().any(|(prior, _)| prior == signature))
        .collect();
    let removed: Vec<&(String, UiElementInfo)> = before
        .iter()
        .filter(|(signature, _)| !after.iter().any(|(next, _)| next == signature))
        .collect();
    let ui_added: Vec<&str> = added
        .iter()
        .map(|(signature, _)| signature.as_str())
        .collect();
    let ui_removed: Vec<&str> = removed
        .iter()
        .map(|(signature, _)| signature.as_str())
        .collect();
    json!({
        "ui_added": ui_added,
        "ui_removed": ui_removed,
        "elements_added": added
            .iter()
            .map(|(_, element)| element_json(element))
            .collect::<Vec<_>>(),
        "elements_removed": removed
            .iter()
            .map(|(_, element)| element_json(element))
            .collect::<Vec<_>>()
    })
}

fn element_json(element: &UiElementInfo) -> Value {
    let bounds = element.bounds;
    let center_x = bounds.x as f32 + bounds.width as f32 / 2.0;
    let center_y = bounds.y as f32 + bounds.height as f32 / 2.0;
    json!({
        "automation_id": element.automation_id,
        "name": element.name,
        "control_type": element.control_type,
        "center_x": center_x,
        "center_y": center_y,
        "bounds": {
            "x": bounds.x,
            "y": bounds.y,
            "width": bounds.width,
            "height": bounds.height
        },
        "patterns": element.patterns,
        "depth": element.depth
    })
}
