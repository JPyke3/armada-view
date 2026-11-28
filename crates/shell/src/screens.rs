use crate::navigation::Screen;
use crate::style::{ACCENT, INK, MUTED, OUTLINE, PANEL, SEMIBOLD};
use crate::Message;
use armada_view_core::SecondaryState;
use iced::alignment::{Horizontal, Vertical};
use iced::gradient::Linear;
use iced::widget::{column, container, horizontal_rule, row, rule, text, Space};
use iced::{border, color, Border, Element, Fill, Radians, Size, Theme};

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

pub fn settings(host: &SecondaryState, window_size: Size) -> Element<'_, Message> {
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
    let section = column![
        text("Bottom display").size(36).font(SEMIBOLD).color(INK),
        details,
    ]
    .spacing(18);

    page(Screen::Settings, section.into())
}

fn page(screen: Screen, body: Element<'_, Message>) -> Element<'_, Message> {
    let heading = text(screen.label()).size(64).font(SEMIBOLD).color(INK);
    container(column![heading, body].spacing(36))
        .padding([64, 64])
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
            text(label).size(30).color(MUTED).width(240),
            text(value)
                .size(32)
                .color(INK)
                .width(Fill)
                .align_x(Horizontal::Right),
        ]
        .align_y(Vertical::Center)
        .spacing(20),
    )
    .padding([26, 0])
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
