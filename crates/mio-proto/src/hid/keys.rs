//! USB HID editing, symbol, function, navigation, and arrow key usages.

// Editing and whitespace keys
/// HID usage for the Enter/Return key.
pub const HID_KEY_ENTER: u32 = 0x28;
/// HID usage for the Escape key.
pub const HID_KEY_ESCAPE: u32 = 0x29;
/// HID usage for the Backspace/Delete key.
pub const HID_KEY_BACKSPACE: u32 = 0x2A;
/// HID usage for the Tab key.
pub const HID_KEY_TAB: u32 = 0x2B;
/// HID usage for the Spacebar key.
pub const HID_KEY_SPACE: u32 = 0x2C;

// Punctuation and symbol keys
/// HID usage for the `-` / `_` key.
pub const HID_KEY_MINUS: u32 = 0x2D;
/// HID usage for the `=` / `+` key.
pub const HID_KEY_EQUAL: u32 = 0x2E;
/// HID usage for the `[` / `{` key.
pub const HID_KEY_LEFT_BRACKET: u32 = 0x2F;
/// HID usage for the `]` / `}` key.
pub const HID_KEY_RIGHT_BRACKET: u32 = 0x30;
/// HID usage for the `\` / `|` key.
pub const HID_KEY_BACKSLASH: u32 = 0x31;
/// HID usage for the non-US `#` / `~` key.
pub const HID_KEY_NON_US_HASH: u32 = 0x32;
/// HID usage for the `;` / `:` key.
pub const HID_KEY_SEMICOLON: u32 = 0x33;
/// HID usage for the `'` / `"` key.
pub const HID_KEY_APOSTROPHE: u32 = 0x34;
/// HID usage for the `` ` `` / `~` key.
pub const HID_KEY_GRAVE_ACCENT: u32 = 0x35;
/// HID usage for the `,` / `<` key.
pub const HID_KEY_COMMA: u32 = 0x36;
/// HID usage for the `.` / `>` key.
pub const HID_KEY_PERIOD: u32 = 0x37;
/// HID usage for the `/` / `?` key.
pub const HID_KEY_SLASH: u32 = 0x38;
/// HID usage for the Caps Lock key.
pub const HID_KEY_CAPS_LOCK: u32 = 0x39;

// Function keys
/// HID usage for the F1 key.
pub const HID_KEY_F1: u32 = 0x3A;
/// HID usage for the F2 key.
pub const HID_KEY_F2: u32 = 0x3B;
/// HID usage for the F3 key.
pub const HID_KEY_F3: u32 = 0x3C;
/// HID usage for the F4 key.
pub const HID_KEY_F4: u32 = 0x3D;
/// HID usage for the F5 key.
pub const HID_KEY_F5: u32 = 0x3E;
/// HID usage for the F6 key.
pub const HID_KEY_F6: u32 = 0x3F;
/// HID usage for the F7 key.
pub const HID_KEY_F7: u32 = 0x40;
/// HID usage for the F8 key.
pub const HID_KEY_F8: u32 = 0x41;
/// HID usage for the F9 key.
pub const HID_KEY_F9: u32 = 0x42;
/// HID usage for the F10 key.
pub const HID_KEY_F10: u32 = 0x43;
/// HID usage for the F11 key.
pub const HID_KEY_F11: u32 = 0x44;
/// HID usage for the F12 key.
pub const HID_KEY_F12: u32 = 0x45;

// Navigation and system keys
/// HID usage for the Print Screen key.
pub const HID_KEY_PRINT_SCREEN: u32 = 0x46;
/// HID usage for the Scroll Lock key.
pub const HID_KEY_SCROLL_LOCK: u32 = 0x47;
/// HID usage for the Pause key.
pub const HID_KEY_PAUSE: u32 = 0x48;
/// HID usage for the Insert key.
pub const HID_KEY_INSERT: u32 = 0x49;
/// HID usage for the Home key.
pub const HID_KEY_HOME: u32 = 0x4A;
/// HID usage for the Page Up key.
pub const HID_KEY_PAGE_UP: u32 = 0x4B;
/// HID usage for the Delete Forward key.
pub const HID_KEY_DELETE: u32 = 0x4C;
/// HID usage for the End key.
pub const HID_KEY_END: u32 = 0x4D;
/// HID usage for the Page Down key.
pub const HID_KEY_PAGE_DOWN: u32 = 0x4E;

// Arrow keys
/// HID usage for the Right Arrow key.
pub const HID_KEY_ARROW_RIGHT: u32 = 0x4F;
/// HID usage for the Left Arrow key.
pub const HID_KEY_ARROW_LEFT: u32 = 0x50;
/// HID usage for the Down Arrow key.
pub const HID_KEY_ARROW_DOWN: u32 = 0x51;
/// HID usage for the Up Arrow key.
pub const HID_KEY_ARROW_UP: u32 = 0x52;
