//! Pure unit tests for verification modes, UIA diffs, and tool schemas.

use mio_mcp::tool_definitions;
use mio_mcp::verify::{diff_ui_elements, parse_verify_mode, VerifyMode};
use mio_proto::{Rect, UiElementInfo, UI_PATTERN_INVOKE};
use serde_json::{json, Value};

fn element(
    automation_id: &str,
    name: &str,
    control_type: &str,
    bounds: Rect,
    patterns: u32,
    depth: u8,
) -> UiElementInfo {
    UiElementInfo {
        automation_id: automation_id.to_owned(),
        name: name.to_owned(),
        control_type: control_type.to_owned(),
        bounds,
        patterns,
        depth,
    }
}

#[test]
fn parse_verify_mode_accepts_full_uia_default_and_rejects_unknown() {
    assert_eq!(parse_verify_mode("full").expect("full"), VerifyMode::Full);
    assert_eq!(parse_verify_mode("uia").expect("uia"), VerifyMode::Uia);
    assert_eq!(
        parse_verify_mode("FULL").expect("upper full"),
        VerifyMode::Full
    );
    assert_eq!(
        parse_verify_mode("Uia").expect("mixed uia"),
        VerifyMode::Uia
    );
    assert_eq!(parse_verify_mode(None).expect("default"), VerifyMode::Full);
    assert_eq!(
        parse_verify_mode(&Value::Null).expect("null"),
        VerifyMode::Full
    );
    assert_eq!(
        parse_verify_mode(&json!("uia")).expect("json"),
        VerifyMode::Uia
    );
    let error = parse_verify_mode("pixels").expect_err("invalid mode");
    assert!(error.to_string().contains("pixels"));
    assert!(error.to_string().contains("full"));
    assert!(error.to_string().contains("uia"));
    assert_eq!(VerifyMode::Full.as_str(), "full");
    assert_eq!(VerifyMode::Uia.as_str(), "uia");
    assert_eq!(VerifyMode::Full.default_wait_ms(), 80);
    assert_eq!(VerifyMode::Uia.default_wait_ms(), 25);
}

#[test]
fn diff_ui_elements_reports_signatures_and_structured_elements() {
    let removed = element(
        "old",
        "Old Button",
        "Button",
        Rect {
            x: 10,
            y: 20,
            width: 30,
            height: 20,
        },
        UI_PATTERN_INVOKE,
        2,
    );
    let kept = element(
        "keep",
        "Keep",
        "Button",
        Rect {
            x: 0,
            y: 0,
            width: 10,
            height: 10,
        },
        0,
        1,
    );
    let added = element(
        "new",
        "New Field",
        "Edit",
        Rect {
            x: 20,
            y: 40,
            width: 40,
            height: 20,
        },
        3,
        4,
    );
    let before = vec![
        ("old-sig".to_owned(), removed),
        ("keep-sig".to_owned(), kept.clone()),
    ];
    let after = vec![("keep-sig".to_owned(), kept), ("new-sig".to_owned(), added)];
    let diff = diff_ui_elements(&before, &after);
    assert_eq!(diff["ui_added"], json!(["new-sig"]));
    assert_eq!(diff["ui_removed"], json!(["old-sig"]));

    let added_json = &diff["elements_added"][0];
    assert_eq!(added_json["automation_id"], "new");
    assert_eq!(added_json["name"], "New Field");
    assert_eq!(added_json["control_type"], "Edit");
    assert_eq!(added_json["center_x"], 40.0);
    assert_eq!(added_json["center_y"], 50.0);
    assert_eq!(
        added_json["bounds"],
        json!({ "x": 20, "y": 40, "width": 40, "height": 20 })
    );
    assert_eq!(added_json["patterns"], 3);
    assert_eq!(added_json["depth"], 4);

    let removed_json = &diff["elements_removed"][0];
    assert_eq!(removed_json["automation_id"], "old");
    assert_eq!(removed_json["center_x"], 25.0);
    assert_eq!(removed_json["center_y"], 30.0);
    assert_eq!(
        removed_json["bounds"],
        json!({ "x": 10, "y": 20, "width": 30, "height": 20 })
    );
    assert_eq!(removed_json["patterns"], UI_PATTERN_INVOKE);
    assert_eq!(removed_json["depth"], 2);

    let unchanged = diff_ui_elements(&before, &before);
    assert_eq!(unchanged["ui_added"], json!([]));
    assert_eq!(unchanged["ui_removed"], json!([]));
    assert_eq!(unchanged["elements_added"], json!([]));
    assert_eq!(unchanged["elements_removed"], json!([]));
}

#[test]
fn tool_schemas_expose_uniform_verify_and_bind_workspace_fields() {
    let definitions = tool_definitions();
    let find = |name: &str| {
        definitions
            .iter()
            .find(|tool| tool.name == name)
            .unwrap_or_else(|| panic!("missing tool {name}"))
    };

    let mut verify_tools = 0;
    for tool in &definitions {
        let properties = tool.input_schema["properties"]
            .as_object()
            .expect("schema properties");
        if properties.contains_key("verify_effect") {
            verify_tools += 1;
            let mode = properties
                .get("verify_mode")
                .unwrap_or_else(|| panic!("{} missing verify_mode", tool.name));
            assert_eq!(mode, &json!({ "type": "string", "enum": ["full", "uia"] }));
        }
    }
    assert_eq!(verify_tools, 8);

    for name in [
        "mio_move_and_click",
        "mio_type_text",
        "mio_press_key",
        "mio_semantic_action",
        "mio_act_mark",
        "mio_click_element",
        "mio_fill_form",
        "mio_run_batch",
    ] {
        let tool = find(name);
        let properties = &tool.input_schema["properties"];
        assert_eq!(properties["verify_effect"], json!({ "type": "boolean" }));
        assert_eq!(
            properties["verify_mode"],
            json!({ "type": "string", "enum": ["full", "uia"] })
        );
    }

    let bind = find("mio_bind_target");
    assert_eq!(
        bind.input_schema["properties"]["workspace_id"],
        json!({ "type": "integer", "minimum": 0, "maximum": 4294967295u64 })
    );
    let required: Vec<&str> = bind.input_schema["required"]
        .as_array()
        .expect("required")
        .iter()
        .map(|value| value.as_str().expect("required string"))
        .collect();
    assert_eq!(required, vec!["seat_id"]);
}
