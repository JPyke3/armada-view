use iced::{color, font, Color, Font};

pub const INK: Color = color!(0xf5f5f5);
pub const MUTED: Color = color!(0xb9b9bd);
pub const ACCENT: Color = color!(0x8abfff);
pub const OUTLINE: Color = color!(0x3a3a3f);
pub const PANEL: Color = color!(0x1d1d20);
pub const SHEET: Color = color!(0x121214);
pub const GAME_CONTROLS: Color = Color { a: 0.4, ..SHEET };
pub const FIELD: Color = color!(0x0b0b0c);
pub const SEMIBOLD: Font = Font {
    weight: font::Weight::Semibold,
    ..Font::DEFAULT
};
