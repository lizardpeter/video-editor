//! Shared sRGB design tokens. Both target adapters consume these values.
pub const BACKGROUND: u32 = 0x0b0c0e;
pub const PANEL: u32 = 0x1b1c20;
pub const CONTROL: u32 = 0x282a30;
pub const EDGE: u32 = 0x35383e;
pub const INK: u32 = 0xf2f4f6;
pub const SECONDARY: u32 = 0xd3d6dc;
pub const MUTED: u32 = 0xa3a8b1;
pub const PRIMARY: u32 = 0x236bc3;
pub const LIVE: u32 = 0x71c1ff;
pub const SELECTED: u32 = 0x233c59;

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
