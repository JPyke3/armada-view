mod chart;

use super::{Metrics, Performance};
use crate::navigation::CAPTION_RIGHT_INSET;
use crate::style::{INK, MUTED, SEMIBOLD};
use crate::Message;
use chart::chart;
use iced::alignment::Vertical;
use iced::gradient::Linear;
use iced::widget::{column, container, row, text, Column, Space};
use iced::{border, color, Color, Element, Fill, Padding, Radians, Size, Theme};

const FRAME: Color = color!(0x62d9ff);
const GPU: Color = color!(0x7de3b0);
const CPU: Color = color!(0xffc882);
const RAM: Color = color!(0xc0a7ff);
const CARD: Color = color!(0x111e30);
const PLOT: Color = color!(0x0b1524);
const EDGE: Color = color!(0x263c53);
const DIM: Color = color!(0x9cabc0);
const TARGET: Color = color!(0xa2b4cf);

pub fn performance(state: &Performance, size: Size) -> Element<'_, Message> {
    let scale = (size.width / 1240.0)
        .min(size.height / 1080.0)
        .clamp(0.55, 1.25);
    let latest = state
        .history
        .back()
        .map_or(Metrics::default(), |sample| sample.metrics);
    let live = latest.fps.is_some() || latest.frame_ms.is_some();
    let badge = container(
        row![
            dot(if live { GPU } else { DIM }, 9.0 * scale),
            label(if live { "MANGOHUD LIVE" } else { "SYSTEM ONLY" }, scale)
        ]
        .spacing(9.0 * scale)
        .align_y(Vertical::Center),
    )
    .padding([8.0 * scale, 13.0 * scale])
    .style(|_| surface(PLOT, 20.0));
    let heading = row![
        column![
            label("ARMADA VIEW   /   TELEMETRY", scale),
            text("Performance")
                .size(58.0 * scale)
                .font(SEMIBOLD)
                .color(INK)
        ]
        .spacing(2.0 * scale),
        Space::with_width(Fill),
        badge,
    ]
    .align_y(Vertical::Center);

    let current = row![
        reading(latest.fps, "FPS", 0, FRAME, 58.0 * scale),
        Space::with_width(10.0 * scale),
        reading(latest.frame_ms, "ms", 1, INK, 38.0 * scale),
        Space::with_width(Fill),
        text("16.7 ms / 60 FPS").size(20.0 * scale).color(TARGET),
    ]
    .spacing(16.0 * scale)
    .align_y(Vertical::Bottom);
    let peak_ms = state
        .history
        .iter()
        .filter_map(|s| s.metrics.frame_ms)
        .fold(0.0, f32::max);
    let frame_max = ((peak_ms * 1.08 / (100.0 / 3.0)).ceil().max(1.0)) * (100.0 / 3.0);
    let plot = chart(state, |m| m.frame_ms, frame_max, FRAME, true)
        .width(Fill)
        .height(Fill);
    let axis = |label: String| text(label).size(17.0 * scale).color(DIM);
    let y_labels = column![
        axis(format!("{frame_max:.1}")),
        Space::with_height(Fill),
        axis(format!("{:.1}", frame_max / 2.0)),
        Space::with_height(Fill),
        axis("0 ms".into()),
    ]
    .width(56.0 * scale)
    .height(Fill)
    .padding(Padding::ZERO.bottom(20.0 * scale));
    let x_labels = row![
        axis("−12 s".into()),
        Space::with_width(Fill),
        axis("−8 s".into()),
        Space::with_width(Fill),
        axis("−4 s".into()),
        Space::with_width(Fill),
        axis("Now".into()),
    ]
    .padding(Padding::ZERO.left(5).right(77.0 * scale));
    let plot = column![
        row![plot, y_labels].spacing(11.0 * scale).height(Fill),
        x_labels
    ];
    let frame_card = container(
        column![
            label("FRAME PACING", scale),
            current,
            container(plot)
                .padding([10.0 * scale, 14.0 * scale])
                .width(Fill)
                .height(Fill)
                .style(|_| surface(PLOT, 11.0)),
        ]
        .spacing(12.0 * scale),
    )
    .padding(24.0 * scale)
    .width(Fill)
    .height(Fill)
    .style(|_| surface(CARD, 16.0));

    let peak_ram = state
        .history
        .iter()
        .filter_map(|s| s.metrics.ram_gib)
        .fold(0.0, f32::max);
    let ram_max = peak_ram.max(1.0).log2().ceil().exp2();
    let mut hardware = row![].spacing(16.0 * scale);
    for (name, unit, ink, max, metric) in [
        (
            "GPU LOAD",
            "%",
            GPU,
            100.0,
            (|m: Metrics| m.gpu) as fn(Metrics) -> Option<f32>,
        ),
        ("CPU LOAD", "%", CPU, 100.0, |m: Metrics| m.cpu),
        ("RAM USED", "GiB", RAM, ram_max, |m: Metrics| m.ram_gib),
    ] {
        let precision = usize::from(unit == "GiB");
        let range = format!("0–{max:.0} {unit}");
        let graph = chart(state, metric, max, ink, false)
            .width(Fill)
            .height(63.0 * scale);
        hardware = hardware.push(card(
            column![
                label(name, scale),
                reading(metric(latest), unit, precision, ink, 38.0 * scale),
                graph,
                text(range).size(16.0 * scale).color(DIM),
            ]
            .spacing(5.0 * scale),
            scale,
        ));
    }

    let footer = container(
        column![
            label("12-SECOND HISTORY", scale),
            text(if live {
                "Frame data from MangoHUD"
            } else {
                "Start MangoHUD logging for FPS and frame time"
            })
            .size(22.0 * scale)
            .color(MUTED),
        ]
        .spacing(5.0 * scale),
    )
    .width(Fill)
    .padding(Padding::ZERO.right(CAPTION_RIGHT_INSET))
    .center_y((187.0 - 46.0 * scale).max(110.0));
    container(column![heading, frame_card, hardware, footer].spacing(19.0 * scale))
        .padding(
            Padding::ZERO
                .top(46.0 * scale)
                .left(50.0 * scale)
                .right(50.0 * scale)
                .bottom(46.0 * scale),
        )
        .width(Fill)
        .height(Fill)
        .style(|_| {
            container::Style::from(
                Linear::new(Radians::PI / 1.15)
                    .add_stop(0.0, color!(0x1b2c42))
                    .add_stop(0.6, color!(0x0c1625))
                    .add_stop(1.0, color!(0x080f1a)),
            )
        })
        .into()
}

fn label(value: &'static str, scale: f32) -> iced::widget::Text<'static> {
    text(value).size(18.0 * scale).font(SEMIBOLD).color(MUTED)
}

fn reading(
    value: Option<f32>,
    unit: &'static str,
    precision: usize,
    ink: Color,
    size: f32,
) -> Element<'static, Message> {
    row![
        text(value.map_or_else(|| "—".to_owned(), |value| format!("{value:.precision$}")))
            .size(size)
            .font(SEMIBOLD)
            .color(if value.is_some() { ink } else { DIM }),
        text(unit).size(size * 0.46).color(MUTED),
    ]
    .spacing(7)
    .align_y(Vertical::Center)
    .into()
}

fn card(body: Column<'_, Message>, scale: f32) -> Element<'_, Message> {
    container(body)
        .padding(18.0 * scale)
        .width(Fill)
        .style(|_| surface(CARD, 14.0))
        .into()
}

fn dot(ink: Color, size: f32) -> Element<'static, Message> {
    container(Space::new(size, size))
        .style(move |_: &Theme| container::Style::from(ink).border(border::rounded(size)))
        .into()
}

fn surface(fill: Color, radius: f32) -> container::Style {
    container::Style::from(fill).border(border::rounded(radius).width(1).color(EDGE))
}
