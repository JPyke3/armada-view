use iced::{color, font, Color, Font};

pub const INK: Color = color!(0xffffff);
pub const MUTED: Color = color!(0x8f98a0);
pub const ACCENT: Color = color!(0x66c0f4);
pub const OUTLINE: Color = color!(0x31404d);
pub const PANEL: Color = color!(0x1b2835);
pub const SELECTED: Color = color!(0x234763);
pub const SHEET: Color = color!(0x101922);
pub const GAME_CONTROLS: Color = Color { a: 0.4, ..SHEET };
pub const FIELD: Color = color!(0x0e141b);
pub const SEMIBOLD: Font = Font {
    weight: font::Weight::Semibold,
    ..Font::DEFAULT
};
