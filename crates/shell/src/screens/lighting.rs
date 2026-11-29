use super::{drag, ui, Action, SettingsUi, INK, OUTLINE};
use iced::widget::{button, column, container, row, Space};
use iced::{alignment::Vertical, border, Color, Fill};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(super) struct Lighting {
    enabled: bool,
    link_brightness: bool,
    color: String,
    saturation: u16,
    max_brightness: u16,
    brightness: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Hue,
    Saturation,
    Brightness,
    Maximum,
}

const POWER: &str = "M12 2v10 M6 5a9 9 0 1 0 12 0";

impl Lighting {
    pub(super) fn parse(value: Value) -> Result<Self, String> {
        let mut lighting: Self = serde_json::from_value(value)
            .map_err(|_| "Lighting settings were not reported.".to_owned())?;
        let hex = lighting.color.trim_start_matches('#');
        if hex.len() != 6
            || !hex.bytes().all(|digit| digit.is_ascii_hexdigit())
            || lighting.saturation > 100
            || lighting.brightness > 100
            || lighting.max_brightness > 100
        {
            return Err("The device returned invalid lighting settings.".to_owned());
        }
        lighting.color = hex.to_ascii_lowercase();
        Ok(lighting)
    }

    pub(super) fn set(&mut self, channel: Channel, value: u16) {
        match channel {
            Channel::Hue if value != self.hue() => {
                let color = hsv(value.min(359), 100, 100);
                self.color = format!(
                    "{:02x}{:02x}{:02x}",
                    quantize(color.r),
                    quantize(color.g),
                    quantize(color.b)
                );
            }
            Channel::Saturation => self.saturation = value.min(100),
            Channel::Brightness if !self.link_brightness => self.brightness = value.min(100),
            Channel::Maximum if self.link_brightness => self.max_brightness = value.clamp(1, 100),
            _ => {}
        }
    }

    pub(super) fn toggle(&mut self, power: bool) {
        if power {
            self.enabled = !self.enabled;
        } else if self.enabled {
            self.link_brightness = !self.link_brightness;
            if self.link_brightness {
                self.max_brightness = self.max_brightness.max(1);
            }
        }
    }

    pub(super) fn args(&self) -> Vec<Value> {
        vec![
            json!(self.enabled),
            json!(self.link_brightness),
            json!(&self.color),
            json!(self.saturation),
            json!(self.max_brightness),
            json!(self.brightness),
        ]
    }

    pub(super) fn enabled(&self) -> bool {
        self.enabled
    }

    fn hue(&self) -> u16 {
        let color = u32::from_str_radix(&self.color, 16).unwrap_or_default();
        let [r, g, b] = [
            ((color >> 16) & 255) as f32,
            ((color >> 8) & 255) as f32,
            (color & 255) as f32,
        ];
        let most = r.max(g).max(b);
        let delta = most - r.min(g).min(b);
        if delta == 0.0 {
            return 0;
        }
        let sector = if most == r {
            (g - b) / delta
        } else if most == g {
            2.0 + (b - r) / delta
        } else {
            4.0 + (r - g) / delta
        };
        ((sector * 60.0).rem_euclid(360.0).round() as u16) % 360
    }
}

fn quantize(value: f32) -> u8 {
    (value * 255.0).round() as u8
}

fn hsv(hue: u16, sat: u16, brightness: u16) -> Color {
    let h = f32::from(hue) / 60.0;
    let value = f32::from(brightness) / 100.0;
    let chroma = value * f32::from(sat) / 100.0;
    let mix = chroma * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u8 % 6 {
        0 => (chroma, mix, 0.0),
        1 => (mix, chroma, 0.0),
        2 => (0.0, chroma, mix),
        3 => (0.0, mix, chroma),
        4 => (mix, 0.0, chroma),
        _ => (chroma, 0.0, mix),
    };
    let offset = value - chroma;
    Color::from_rgb(r + offset, g + offset, b + offset)
}

pub(super) fn view(settings: &SettingsUi) -> ui::Ui<'_> {
    let Some(editor) = &settings.lighting else {
        return if settings.busy() {
            ui::muted("Reading stick lighting…").into()
        } else {
            column![
                ui::empty(
                    "Lighting unavailable",
                    "Armada Control did not report lighting settings."
                ),
                ui::action("Try again", Some(Action::Reload))
            ]
            .spacing(16)
            .into()
        };
    };
    let state = settings
        .lighting_draft
        .as_ref()
        .map_or_else(|| editor.value(), |(_, draft)| draft);
    let hue = state.hue();
    let active = state.enabled;
    let brightness = if state.link_brightness {
        state.max_brightness
    } else {
        state.brightness
    };
    let swatch = if state.enabled {
        hsv(hue, state.saturation, brightness)
    } else {
        ui::BACK
    };
    let preview = row![
        container(Space::new(78, 78)).style(move |_| container::Style::default()
            .background(swatch)
            .border(border::rounded(40).width(3).color(OUTLINE))),
        column![
            ui::label("Output preview"),
            ui::rail_error(
                editor.failed,
                "Could not change lighting. Restored the last confirmed settings."
            )
        ],
        Space::with_width(Fill),
        button(
            container(ui::icon_ink(
                POWER,
                40,
                if state.enabled { ui::BACK } else { INK }
            ))
            .center(Fill)
        )
        .width(94)
        .height(88)
        .on_press(ui::msg(Action::LightingToggle(true)))
        .style(move |_, status| ui::button_style(status, state.enabled, true)),
    ]
    .spacing(24)
    .align_y(Vertical::Center);
    let hue_track = [0, 60, 120, 180, 240, 300, 360].map(|h| hsv(h, 100, 100));
    column![
        preview,
        field(
            "Hue",
            format!("{hue}°"),
            hue,
            0,
            359,
            &hue_track,
            active,
            Channel::Hue
        ),
        field(
            "Saturation",
            format!("{}%", state.saturation),
            state.saturation,
            0,
            100,
            &[INK, hsv(hue, 100, 100)],
            active,
            Channel::Saturation
        ),
        field(
            if state.link_brightness {
                "Maximum brightness"
            } else {
                "Brightness"
            },
            format!("{brightness}%"),
            brightness,
            u16::from(state.link_brightness),
            100,
            &[Color::BLACK, hsv(hue, state.saturation, 100)],
            active,
            if state.link_brightness {
                Channel::Maximum
            } else {
                Channel::Brightness
            }
        ),
        ui::toggle(
            ui::Icon::Sun,
            "Smart brightness",
            state.link_brightness,
            active.then_some(Action::LightingToggle(false))
        ),
        if state.link_brightness {
            ui::Ui::from(ui::note(
                "Lighting follows the main display, up to the maximum shown above.",
            ))
        } else {
            ui::Ui::from(Space::with_height(0))
        },
    ]
    .spacing(19)
    .into()
}

#[allow(clippy::too_many_arguments)]
fn field<'a>(
    name: &'a str,
    value: String,
    position: u16,
    low: u16,
    high: u16,
    colors: &[Color],
    active: bool,
    channel: Channel,
) -> ui::Ui<'a> {
    use ui::Icon;
    let (symbol, change): (Icon, fn(u16) -> Action) = match channel {
        Channel::Hue => (Icon::Lighting, |v| Action::LightingEdit(Channel::Hue, v)),
        Channel::Saturation => (Icon::Sliders, |v| {
            Action::LightingEdit(Channel::Saturation, v)
        }),
        Channel::Brightness => (Icon::Sun, |v| Action::LightingEdit(Channel::Brightness, v)),
        Channel::Maximum => (Icon::Sun, |v| Action::LightingEdit(Channel::Maximum, v)),
    };
    column![
        row![
            ui::row_label(symbol, name),
            Space::with_width(Fill),
            ui::muted(value)
        ]
        .align_y(Vertical::Center),
        ui::Ui::from(drag::Rail {
            value: position,
            low,
            high,
            track: drag::gradient(colors),
            change,
            release: Some(Action::LightingCommit(channel)),
            cancel: Some(Action::LightingCancel(channel)),
            enabled: active,
        }),
    ]
    .spacing(10)
    .into()
}
