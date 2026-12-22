//! Pure unit tests for semantic locators and UTF-8 block chunking.

use mio_mcp::tools::input::split_text_chunks;
use mio_mcp::tools::semantic_ops::find_element;
use mio_proto::{Rect, UiElementInfo, MAX_TEXT_COMMIT_BYTES, UI_PATTERN_INVOKE};

fn element(id: &str, name: &str, control_type: &str, patterns: u32) -> UiElementInfo {
    UiElementInfo {
        automation_id: id.to_owned(),
        name: name.to_owned(),
        control_type: control_type.to_owned(),
        bounds: Rect {
            x: 0,
            y: 0,
            width: 10,
            height: 10,
        },
        patterns,
        depth: 1,
    }
}

#[test]
fn find_element_supports_all_locator_forms() {
    let elements = vec![
        element("email", "Email Address", "Edit", 0),
        element("submit", "Submit", "Button", UI_PATTERN_INVOKE),
        element("password", "Password", "Edit", 0),
    ];
    let id = |locator: &str| find_element(&elements, locator).map(|e| e.automation_id.as_str());
    assert_eq!(id("id:email"), Some("email"));
    assert_eq!(id("id:EMAIL"), Some("email"));
    assert_eq!(id("name:Submit"), Some("submit"));
    assert_eq!(id("name:emai"), Some("email"));
    assert_eq!(id("role:Edit"), Some("email"));
    assert_eq!(id("role:Edit#0"), Some("email"));
    assert_eq!(id("role:Edit#1"), Some("password"));
    assert_eq!(id("role:Edit#5"), None);
    assert_eq!(id("role:button"), Some("submit"));
    assert_eq!(id("pass"), Some("password"));
    assert_eq!(id("submit"), Some("submit"));
    assert_eq!(id("missing"), None);
    assert_eq!(id(""), None);
}

#[test]
fn insert_block_chunk_splitting_respects_utf8_boundaries() {
    let short = "héllo 🌍 wörld";
    assert_eq!(split_text_chunks(short, MAX_TEXT_COMMIT_BYTES), vec![short]);
    assert_eq!(split_text_chunks("", MAX_TEXT_COMMIT_BYTES), vec![""]);

    let long = "é".repeat(5000);
    let chunks = split_text_chunks(&long, MAX_TEXT_COMMIT_BYTES);
    assert_eq!(chunks.len(), 3);
    for chunk in &chunks {
        assert!(chunk.len() <= MAX_TEXT_COMMIT_BYTES);
    }
    assert_eq!(chunks.concat(), long);

    // 4094 ASCII bytes + 4-byte emoji cannot split inside the emoji.
    let boundary = format!("{}🌍", "a".repeat(4094));
    let chunks = split_text_chunks(&boundary, MAX_TEXT_COMMIT_BYTES);
    assert_eq!(chunks.len(), 2);
    assert_eq!(chunks[0].len(), 4094);
    assert_eq!(chunks[1], "🌍");
    assert_eq!(chunks.concat(), boundary);
}
