use crate::navigation::{self, Screen};
use crate::style::{ACCENT, INK, MUTED, OUTLINE, PANEL, SEMIBOLD};
use crate::Message;
use armada_view_core::SecondaryState;
use iced::alignment::{Horizontal, Vertical};
use iced::gradient::Linear;
use iced::widget::{
    button, column, container, horizontal_rule, row, rule, scrollable, text, Space,
};
use iced::{border, color, Border, Element, Fill, Padding, Radians, Size, Theme};
use std::num::NonZeroU64;

const PAGE_INSET: u16 = 64;
const TIMEOUT_OPTIONS: [(u64, &str); 5] = [
    (15, "15 sec"),
    (30, "30 sec"),
    (60, "1 min"),
    (120, "2 min"),
    (300, "5 min"),
];

pub fn performance<'a>() -> Element<'a, Message> {
    let bar = |height| {
        container(Space::new(8, height))
            .style(|_| container::Style::from(ACCENT).border(border::rounded(2)))
    };
    let glyph = row![bar(16), bar(28), bar(40)]
        .spacing(6)
        .align_y(Vertical::Bottom);
    let status = container(
        row![
            glyph,
            text("No game metrics available")
                .size(34)
                .font(SEMIBOLD)
                .color(INK),
        ]
        .align_y(Vertical::Center)
        .spacing(24),
    )
    .width(Fill)
    .padding([36, 32])
    .style(group_style);

    page(Screen::Performance, status.into())
}

pub fn settings<'a>(
    host: &'a SecondaryState,
    window_size: Size,
    ambient_seconds: NonZeroU64,
    error: Option<&'static str>,
) -> Element<'a, Message> {
    let current = TIMEOUT_OPTIONS
        .iter()
        .find(|(seconds, _)| *seconds == ambient_seconds.get())
        .map(|(_, label)| (*label).to_string())
        .unwrap_or_else(|| format!("{} sec", ambient_seconds.get()));
    let choices = row(TIMEOUT_OPTIONS.into_iter().map(|(seconds, label)| {
        let seconds = NonZeroU64::new(seconds).unwrap();
        timeout_choice(seconds, label, ambient_seconds == seconds)
    }))
    .spacing(12);
    let mut controls = column![
        row![
            text("Inactivity timeout")
                .size(32)
                .font(SEMIBOLD)
                .color(INK),
            Space::with_width(Fill),
            text(format!("Current: {current}")).size(28).color(ACCENT),
        ]
        .align_y(Vertical::Center),
        text("Dim the bottom display after this much time without input.")
            .size(27)
            .color(MUTED),
        choices,
    ]
    .spacing(16);
    if let Some(error) = error {
        controls = controls.push(text(error).size(24).color(color!(0xffb5a7)));
    }
    let ambient = container(controls)
        .width(Fill)
        .padding(28)
        .style(group_style);

    let dimensions = format!("{:.0} × {:.0} px", window_size.width, window_size.height);
    let details = container(column![
        detail("Device", host.name.as_str()),
        separator(),
        detail("Connector", host.panel.connector.as_str()),
        separator(),
        detail("Touchscreen", host.panel.touchscreen.as_str()),
        separator(),
        detail("Window size", dimensions),
    ])
    .padding([0, 32])
    .width(Fill)
    .style(group_style);
    let sections = column![
        column![section_title("Ambient mode"), ambient].spacing(16),
        column![section_title("Bottom display info"), details].spacing(16),
    ]
    .spacing(32)
    .padding(Padding::ZERO.right(12));
    let body = container(scrollable(sections).height(Fill))
        .height(Fill)
        .padding(Padding::ZERO.bottom(navigation::MENU_FOOTER - PAGE_INSET));
    page(Screen::Settings, body.into())
}

fn section_title(title: &'static str) -> iced::widget::Text<'static> {
    text(title).size(33).font(SEMIBOLD).color(INK)
}

fn timeout_choice<'a>(
    seconds: NonZeroU64,
    label: &'static str,
    selected: bool,
) -> Element<'a, Message> {
    button(container(text(label).size(28).font(SEMIBOLD)).center(Fill))
        .on_press(Message::SetAmbientTimeout(seconds))
        .width(Fill)
        .height(72)
        .padding(0)
        .style(move |_, status| {
            let background = match (selected, status) {
                (true, button::Status::Pressed) => color!(0x579bcf),
                (true, _) => ACCENT,
                (false, button::Status::Pressed) => color!(0x345470),
                (false, button::Status::Hovered) => color!(0x2a425b),
                (false, _) => color!(0x203247),
            };
            button::Style {
                background: Some(background.into()),
                text_color: if selected { color!(0x101925) } else { INK },
                border: border::rounded(8)
                    .width(1)
                    .color(if selected { ACCENT } else { OUTLINE }),
                ..button::Style::default()
            }
        })
        .into()
}

fn page(screen: Screen, body: Element<'_, Message>) -> Element<'_, Message> {
    let heading = text(screen.label()).size(64).font(SEMIBOLD).color(INK);
    container(column![heading, body].spacing(36))
        .padding(PAGE_INSET)
        .width(Fill)
        .height(Fill)
        .style(|_| {
            let gradient = Linear::new(Radians::PI)
                .add_stop(0.0, color!(0x203045))
                .add_stop(1.0, color!(0x101925));
            container::Style::from(gradient)
        })
        .into()
}

fn detail<'a>(label: &'static str, value: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    container(
        row![
            text(label).size(25).color(MUTED).width(190),
            text(value)
                .size(25)
                .color(INK)
                .width(Fill)
                .align_x(Horizontal::Right),
        ]
        .align_y(Vertical::Center)
        .spacing(20),
    )
    .padding([13, 0])
    .into()
}

fn separator<'a>() -> Element<'a, Message> {
    horizontal_rule(1)
        .style(|_| rule::Style {
            color: OUTLINE,
            width: 1,
            radius: 0.0.into(),
            fill_mode: rule::FillMode::Full,
        })
        .into()
}

fn group_style(_theme: &Theme) -> container::Style {
    container::Style::from(PANEL).border(Border {
        color: OUTLINE,
        width: 1.0,
        radius: 10.0.into(),
    })
}
