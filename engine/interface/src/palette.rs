//! Shared sRGB design tokens. Both target adapters consume these values.
pub const BACKGROUND: u32 = 0x05070c;
pub const PANEL: u32 = 0x10192c;
pub const CONTROL: u32 = 0x1b2843;
pub const EDGE: u32 = 0x293954;
pub const INK: u32 = 0xeef3ff;
pub const SECONDARY: u32 = 0xc6d2ea;
pub const MUTED: u32 = 0xa9b5cd;
pub const PRIMARY: u32 = 0x1f5cff;
pub const LIVE: u32 = 0x52e5ff;
pub const SELECTED: u32 = 0x203d77;

pub const TOKENS: [(&str, u32); 10] = [
    ("bg", BACKGROUND),
    ("panel", PANEL),
    ("raised", CONTROL),
    ("border", EDGE),
    ("text", INK),
    ("secondary", SECONDARY),
    ("muted", MUTED),
    ("primary", PRIMARY),
    ("accent", LIVE),
    ("active", SELECTED),
];
