#![no_main]
//! Fuzz JSON cursor themes and built-in presets at the untrusted theme boundary.

use libfuzzer_sys::fuzz_target;
use mio_overlay::CursorTheme;

fuzz_target!(|data: &[u8]| {
    let Ok(spec) = std::str::from_utf8(data) else {
        return;
    };

    for parsed in [CursorTheme::parse_spec(spec), CursorTheme::from_json(spec)] {
        let Ok(theme) = parsed else {
            continue;
        };

        // Every accepted theme must satisfy validation and serialize cleanly.
        theme
            .validate()
            .expect("accepted theme must pass validate()");
        let json = theme
            .to_json()
            .expect("valid theme must serialize via to_json()");

        // Serialized themes must remain valid and roundtrip through from_json().
        let reparsed =
            CursorTheme::from_json(&json).expect("serialized theme must parse back from JSON");
        assert_eq!(reparsed, theme, "theme must survive a JSON roundtrip");
    }
});
