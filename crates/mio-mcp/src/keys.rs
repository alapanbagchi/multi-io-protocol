//! Human-readable key names and shortcut combinations for `mio_press_key`.

use anyhow::{anyhow, bail, Result};
use mio_proto::*;
use serde_json::Value;

/// Resolved HID usage code and modifier bitmask for one key press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeySpec {
    /// USB HID usage code on page `0x07`.
    pub usage: u32,
    /// Active modifier bitmask.
    pub modifiers: u16,
}

/// Parses a single key name or a shortcut such as `"Ctrl+Shift+Z"`.
pub fn parse_key_spec(spec: &str) -> Result<KeySpec> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        bail!("key must not be empty");
    }
    if let Some((modifier_part, key_part)) = trimmed.rsplit_once('+') {
        let mut modifiers = 0u16;
        for token in modifier_part.split('+') {
            if token.trim().is_empty() {
                bail!("empty modifier in key shortcut `{spec}`");
            }
            modifiers |= modifier_bit(token)?;
        }
        if key_part.trim().is_empty() {
            bail!("missing key after '+' in `{spec}`");
        }
        return Ok(KeySpec {
            usage: key_usage(key_part)?,
            modifiers,
        });
    }
    let usage = key_usage(trimmed)?;
    let upper_letter =
        trimmed.chars().count() == 1 && trimmed.chars().all(|c| c.is_ascii_uppercase());
    let modifiers = if upper_letter { HID_MOD_LSHIFT } else { 0 };
    Ok(KeySpec { usage, modifiers })
}

/// Maps one modifier name (`ctrl`, `shift`, `alt`, `win`, ...) to its HID bit.
pub fn modifier_bit(name: &str) -> Result<u16> {
    match name.trim().to_ascii_lowercase().as_str() {
        "ctrl" | "control" | "lctrl" => Ok(HID_MOD_LCTRL),
        "shift" | "lshift" => Ok(HID_MOD_LSHIFT),
        "alt" | "lalt" | "option" => Ok(HID_MOD_LALT),
        "win" | "windows" | "super" | "meta" | "cmd" | "command" | "lgui" => Ok(HID_MOD_LGUI),
        other => bail!("unknown modifier `{other}`; expected ctrl, shift, alt, or win"),
    }
}

/// Parses the `modifiers` argument: string array or legacy `u16` bitmask.
pub fn parse_modifiers_value(value: Option<&Value>) -> Result<u16> {
    match value {
        None | Some(Value::Null) => Ok(0),
        Some(Value::Array(items)) => {
            let mut bits = 0u16;
            for item in items {
                let name = item
                    .as_str()
                    .ok_or_else(|| anyhow!("modifiers entries must be strings"))?;
                bits |= modifier_bit(name)?;
            }
            Ok(bits)
        }
        Some(Value::Number(number)) => {
            let raw = number
                .as_u64()
                .ok_or_else(|| anyhow!("modifiers bitmask must be a non-negative integer"))?;
            u16::try_from(raw).map_err(|_| anyhow!("modifiers bitmask is out of range for u16"))
        }
        Some(_) => bail!("modifiers must be an array of strings or a u16 bitmask"),
    }
}

/// Resolves either a `key` name/combo or a legacy `hid_usage`.
pub fn resolve_key(
    key: Option<&str>,
    hid_usage: Option<u32>,
    explicit_modifiers: u16,
) -> Result<KeySpec> {
    if let Some(spec) = key {
        let parsed = parse_key_spec(spec)?;
        return Ok(KeySpec {
            usage: parsed.usage,
            modifiers: parsed.modifiers | explicit_modifiers,
        });
    }
    let usage = hid_usage.ok_or_else(|| anyhow!("provide either `key` or `hid_usage`"))?;
    Ok(KeySpec {
        usage,
        modifiers: explicit_modifiers,
    })
}

fn key_usage(token: &str) -> Result<u32> {
    let trimmed = token.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.chars().count() == 1 {
        let ch = lower.chars().next().unwrap_or_default();
        if ch.is_ascii_lowercase() {
            return Ok(HID_KEY_A + (ch as u32 - 'a' as u32));
        }
        if ch.is_ascii_digit() {
            return Ok(if ch == '0' {
                HID_KEY_0
            } else {
                HID_KEY_1 + (ch as u32 - '1' as u32)
            });
        }
        if let Some(usage) = punctuation_usage(ch) {
            return Ok(usage);
        }
    }
    match lower.as_str() {
        "enter" | "return" => Ok(HID_KEY_ENTER),
        "escape" | "esc" => Ok(HID_KEY_ESCAPE),
        "tab" => Ok(HID_KEY_TAB),
        "space" => Ok(HID_KEY_SPACE),
        "backspace" => Ok(HID_KEY_BACKSPACE),
        "delete" | "del" => Ok(HID_KEY_DELETE),
        "insert" | "ins" => Ok(HID_KEY_INSERT),
        "home" => Ok(HID_KEY_HOME),
        "end" => Ok(HID_KEY_END),
        "pageup" | "pgup" => Ok(HID_KEY_PAGE_UP),
        "pagedown" | "pgdn" => Ok(HID_KEY_PAGE_DOWN),
        "arrowup" | "up" => Ok(HID_KEY_ARROW_UP),
        "arrowdown" | "down" => Ok(HID_KEY_ARROW_DOWN),
        "arrowleft" | "left" => Ok(HID_KEY_ARROW_LEFT),
        "arrowright" | "right" => Ok(HID_KEY_ARROW_RIGHT),
        "ctrl" | "control" => Ok(HID_KEY_LCTRL),
        "shift" => Ok(HID_KEY_LSHIFT),
        "alt" => Ok(HID_KEY_LALT),
        "win" | "super" | "meta" => Ok(HID_KEY_LGUI),
        _ => {
            let f_number = lower.strip_prefix('f').and_then(|s| s.parse::<u32>().ok());
            if let Some(number) = f_number.filter(|n| (1..=12).contains(n)) {
                return Ok(HID_KEY_F1 + (number - 1));
            }
            bail!("unknown key `{token}`")
        }
    }
}

fn punctuation_usage(ch: char) -> Option<u32> {
    Some(match ch {
        '-' => HID_KEY_MINUS,
        '=' => HID_KEY_EQUAL,
        '[' => HID_KEY_LEFT_BRACKET,
        ']' => HID_KEY_RIGHT_BRACKET,
        '\\' => HID_KEY_BACKSLASH,
        ';' => HID_KEY_SEMICOLON,
        '\'' => HID_KEY_APOSTROPHE,
        ',' => HID_KEY_COMMA,
        '.' => HID_KEY_PERIOD,
        '/' => HID_KEY_SLASH,
        '`' => HID_KEY_GRAVE_ACCENT,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_shortcut_combos() {
        let save = parse_key_spec("Ctrl+S").expect("ctrl+s");
        assert_eq!((save.usage, save.modifiers), (HID_KEY_S, HID_MOD_LCTRL));
        let tab = parse_key_spec("Ctrl+Shift+Tab").expect("ctrl+shift+tab");
        assert_eq!(tab.usage, HID_KEY_TAB);
        assert_eq!(tab.modifiers, HID_MOD_LCTRL | HID_MOD_LSHIFT);
        let redo = parse_key_spec("Ctrl+Shift+Z").expect("redo");
        assert_eq!(redo.usage, HID_KEY_Z);
        assert_eq!(redo.modifiers, HID_MOD_LCTRL | HID_MOD_LSHIFT);
    }

    #[test]
    fn parses_named_and_function_keys() {
        assert_eq!(
            parse_key_spec("ArrowDown").expect("down").usage,
            HID_KEY_ARROW_DOWN
        );
        assert_eq!(
            parse_key_spec("Down").expect("alias").usage,
            HID_KEY_ARROW_DOWN
        );
        assert_eq!(
            parse_key_spec("Backspace").expect("bs").usage,
            HID_KEY_BACKSPACE
        );
        assert_eq!(parse_key_spec("Esc").expect("esc").usage, HID_KEY_ESCAPE);
        assert_eq!(parse_key_spec("f12").expect("f12").usage, HID_KEY_F12);
        let alt_f4 = parse_key_spec("Alt+F4").expect("alt+f4");
        assert_eq!(alt_f4.usage, HID_KEY_F4);
        assert_eq!(alt_f4.modifiers, HID_MOD_LALT);
        let win_r = parse_key_spec("Win+R").expect("win+r");
        assert_eq!(win_r.usage, HID_KEY_R);
        assert_eq!(win_r.modifiers, HID_MOD_LGUI);
    }

    #[test]
    fn uppercase_standalone_letter_sets_shift() {
        let upper = parse_key_spec("A").expect("upper");
        assert_eq!((upper.usage, upper.modifiers), (HID_KEY_A, HID_MOD_LSHIFT));
        assert_eq!(parse_key_spec("a").expect("lower").modifiers, 0);
    }

    #[test]
    fn supports_legacy_hid_usage_and_modifiers() {
        let legacy = resolve_key(None, Some(HID_KEY_ENTER), HID_MOD_LCTRL).expect("legacy");
        assert_eq!(legacy.usage, HID_KEY_ENTER);
        assert_eq!(legacy.modifiers, HID_MOD_LCTRL);
        assert!(resolve_key(None, None, 0).is_err());
        let list = serde_json::json!(["ctrl", "shift"]);
        let bits = parse_modifiers_value(Some(&list)).expect("list");
        assert_eq!(bits, HID_MOD_LCTRL | HID_MOD_LSHIFT);
        let mask = serde_json::json!(HID_MOD_LALT | HID_MOD_LSHIFT);
        assert_eq!(
            parse_modifiers_value(Some(&mask)).expect("mask"),
            HID_MOD_LALT | HID_MOD_LSHIFT
        );
    }
}
