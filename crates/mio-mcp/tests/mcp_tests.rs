//! Integration tests for the MIO MCP stdio server loop.

use std::io::Cursor;

use mio_mcp::tools::{parse_hex_color, theme_to_json};
use mio_mcp::{run_stdio, tool_definitions, tool_image_result, ContentItem, McpConfig, McpServer};
use serde_json::{json, Value};

fn drive(input: &str) -> Vec<Value> {
    let mut server = McpServer::new(McpConfig::default());
    let mut output = Vec::new();
    run_stdio(&mut server, Cursor::new(input.as_bytes()), &mut output).expect("stdio loop");
    let text = String::from_utf8(output).expect("utf-8 output");
    text.lines()
        .map(|line| serde_json::from_str(line).expect("valid JSON-RPC line"))
        .collect()
}

fn request(id: u64, method: &str) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "method": method }).to_string()
}

#[test]
fn initialize_returns_mcp_2024_11_05_capabilities() {
    let line = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2024-11-05",
            "capabilities": {},
            "clientInfo": { "name": "test", "version": "0.1.0" }
        }
    })
    .to_string();
    let responses = drive(&format!("{line}\n"));
    assert_eq!(responses.len(), 1);
    let response = &responses[0];
    assert_eq!(response["jsonrpc"], "2.0");
    assert_eq!(response["id"], 1);
    let result = &response["result"];
    assert_eq!(result["protocolVersion"], "2024-11-05");
    assert_eq!(result["capabilities"]["tools"], json!({}));
    assert_eq!(result["serverInfo"]["name"], "mio-mcp");
    assert_eq!(result["serverInfo"]["version"], env!("CARGO_PKG_VERSION"));
    assert!(response.get("error").is_none());
}

#[test]
fn notifications_initialized_produces_no_output() {
    let notification = json!({
        "jsonrpc": "2.0",
        "method": "notifications/initialized"
    })
    .to_string();
    let ping = request(2, "ping");
    let responses = drive(&format!("{notification}\n{ping}\n"));
    assert_eq!(responses.len(), 1);
    assert_eq!(responses[0]["id"], 2);
    assert_eq!(responses[0]["result"], json!({}));
}

#[test]
fn ping_returns_empty_result() {
    let responses = drive(&format!("{}\n", request(7, "ping")));
    assert_eq!(responses.len(), 1);
    assert_eq!(responses[0]["id"], 7);
    assert_eq!(responses[0]["result"], json!({}));
    assert!(responses[0].get("error").is_none());
}

#[test]
fn tools_list_advertises_twenty_seven_tools_with_valid_schemas() {
    let responses = drive(&format!("{}\n", request(3, "tools/list")));
    assert_eq!(responses.len(), 1);
    let tools = responses[0]["result"]["tools"]
        .as_array()
        .expect("tools array");
    assert_eq!(tools.len(), 27);

    let expected = [
        "mio_list_workspaces",
        "mio_list_windows",
        "mio_inspect_window",
        "mio_create_seat",
        "mio_destroy_seat",
        "mio_bind_target",
        "mio_set_cursor_theme",
        "mio_move_and_click",
        "mio_type_text",
        "mio_press_key",
        "mio_semantic_action",
        "mio_poll_events",
        "mio_capture_window",
        "mio_scroll",
        "mio_drag",
        "mio_discover_cdp_targets",
        "mio_resume_emergency_stop",
        "mio_transfer_lease",
        "mio_acquire_region_lock",
        "mio_capture_annotated",
        "mio_act_mark",
        "mio_click_element",
        "mio_fill_form",
        "mio_wait_for_ui",
        "mio_wait_for_visual_change",
        "mio_run_batch",
        "mio_insert_block",
    ];
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().expect("tool name"))
        .collect();
    assert_eq!(names, expected);

    for tool in tools {
        let schema = &tool["inputSchema"];
        assert_eq!(schema["type"], "object", "schema for {}", tool["name"]);
        let properties = schema["properties"]
            .as_object()
            .expect("schema properties object");
        if let Some(required) = schema.get("required").and_then(Value::as_array) {
            for key in required {
                let key = key.as_str().expect("required key string");
                assert!(
                    properties.contains_key(key),
                    "required key {key} missing from properties for {}",
                    tool["name"]
                );
            }
        }
        assert!(
            tool["description"].as_str().is_some_and(|d| !d.is_empty()),
            "description for {}",
            tool["name"]
        );
    }
    assert_eq!(tool_definitions().len(), 27);
}

#[test]
fn unknown_method_returns_method_not_found() {
    let responses = drive(&format!("{}\n", request(9, "does/not/exist")));
    assert_eq!(responses.len(), 1);
    assert_eq!(responses[0]["id"], 9);
    assert!(responses[0].get("result").is_none());
    assert_eq!(responses[0]["error"]["code"], -32601);
    assert!(responses[0]["error"]["message"]
        .as_str()
        .is_some_and(|m| m.contains("does/not/exist")));
}

#[test]
fn invalid_json_returns_parse_error() {
    let responses = drive("{not valid json\n");
    assert_eq!(responses.len(), 1);
    assert_eq!(responses[0]["id"], Value::Null);
    assert_eq!(responses[0]["error"]["code"], -32700);
    assert!(responses[0].get("result").is_none());
}

#[test]
fn hex_color_parser_supports_rgb_and_rgba() {
    assert_eq!(parse_hex_color("#FF9500").expect("rgb"), 0xFF95_00FF);
    assert_eq!(parse_hex_color("#ff9500").expect("lowercase"), 0xFF95_00FF);
    assert_eq!(parse_hex_color("#11223344").expect("rgba"), 0x1122_3344);
    assert_eq!(parse_hex_color("#00000000").expect("transparent"), 0);
    assert!(parse_hex_color("FF9500").is_err());
    assert!(parse_hex_color("#12345").is_err());
    assert!(parse_hex_color("#GGGGGG").is_err());
    assert!(parse_hex_color("#1234567").is_err());
}

#[test]
fn theme_conversion_handles_presets_and_objects() {
    assert_eq!(
        theme_to_json(&json!("dark-core")).expect("preset"),
        "dark-core"
    );
    let theme = json!({
        "name": "custom",
        "points": [[0.0, 0.0], [12.0, 4.0]],
        "fill": "#FF9500"
    });
    let converted = theme_to_json(&theme).expect("object");
    let parsed: Value = serde_json::from_str(&converted).expect("valid json");
    assert_eq!(parsed, theme);
    assert!(theme_to_json(&json!(42)).is_err());
    assert!(theme_to_json(&json!(["a"])).is_err());
}

#[test]
fn image_content_serializes_with_mime_type_and_base64_data() {
    let result = tool_image_result(json!({ "width": 2 }), &[0x89, 0x50], "image/png".to_owned());
    let encoded = serde_json::to_value(&result).expect("serialize result");
    assert_eq!(encoded["isError"], false);
    let content = encoded["content"].as_array().expect("content array");
    assert_eq!(content.len(), 2);
    assert_eq!(content[0]["type"], "image");
    assert_eq!(content[0]["data"], "iVA=");
    assert_eq!(content[0]["mimeType"], "image/png");
    assert_eq!(content[1]["type"], "text");
    assert!(content[1]["text"]
        .as_str()
        .is_some_and(|text| text.contains("width")));

    let item = ContentItem::Image {
        data: "iVA=".to_owned(),
        mime_type: "image/png".to_owned(),
    };
    let item_json = serde_json::to_value(&item).expect("serialize item");
    assert_eq!(item_json["type"], "image");
    assert_eq!(item_json["mimeType"], "image/png");
}

#[test]
fn mcp_config_carries_auth_token() {
    let default_config = McpConfig::default();
    assert!(default_config.auth_token.is_empty());
    let config = McpConfig {
        auth_token: "secret-token".to_owned(),
        ..McpConfig::default()
    };
    assert_eq!(config.auth_token, "secret-token");
}
