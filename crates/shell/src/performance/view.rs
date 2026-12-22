mod chart;

use super::battery::Status;
use super::telemetry::{GpuMemory, Memory, Pacing, Processor};
use super::{Performance, Section};
use crate::style::{ACCENT, INK, MUTED, OUTLINE, PANEL, SEMIBOLD};
use crate::Message;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{
    button, column, container, horizontal_rule, progress_bar, row, rule, svg, text, tooltip,
    Column, Space, Text,
};
use iced::{border, color, Color, Element, Fill, Size};
use std::borrow::Cow;

const MINT: Color = color!(0x77dccb);
const LAVENDER: Color = color!(0xc3a6f2);
const AMBER: Color = color!(0xe7bb7b);
const TABS: Color = color!(0x19191b);
const SELECTED: Color = color!(0x343438);
const NOT_REPORTED: &str = "Not reported";
const NOT_APPLICABLE: &str = "Not applicable";

pub fn performance<'a>(
    state: &'a Performance,
    size: Size,
    game_name: Option<&'a str>,
) -> Element<'a, Message> {
    let scale = (size.width / 1240.0).min(size.height / 1080.0);
    let game = match (game_name, state.game) {
        (Some(name), _) => short_name(name),
        (None, Some(game)) => Cow::Owned(format!("Game {}", game.id)),
        (None, None) => Cow::Borrowed("Device only"),
    };
    let heading = row![
        value("Performance", 52.0, INK, scale),
        Space::with_width(Fill),
        copy(game, 32.0, MUTED, scale).align_x(Horizontal::Right),
    ]
    .spacing(24.0 * scale)
    .height(64.0 * scale)
    .align_y(Vertical::Center);
    let subheading = row![
        copy(section_name(state.section), 36.0, INK, scale),
        Space::with_width(Fill),
        sections(state.section, scale),
    ]
    .align_y(Vertical::Center);
    let has_game = game_name.is_some() || state.game.is_some();
    let cpu_clock = if state.device.cpu_clock_is_policy_max {
        "Highest clock"
    } else {
        "Clock"
    };
    let body: Element<'_, Message> = match state.section {
        Section::Frame => match &state.pacing {
            Some(pacing) => frame(pacing, scale),
            None => no_feed(has_game, scale),
        },
        Section::Compute => row![
            processor("CPU", state.device.cpu, cpu_clock, scale),
            processor("GPU", state.device.gpu, "Clock", scale),
        ]
        .spacing(24.0 * scale)
        .into(),
        Section::Memory => memory(state.device.memory, has_game, scale),
        Section::Battery => battery(state, scale),
    };
    column![
        heading,
        Space::with_height(24.0 * scale),
        subheading,
        Space::with_height(34.0 * scale),
        body,
    ]
    .width(Fill)
    .into()
}

fn short_name(name: &str) -> Cow<'_, str> {
    match name.char_indices().nth(28) {
        Some((end, _)) => Cow::Owned(format!("{}…", &name[..end])),
        None => Cow::Borrowed(name),
    }
}

fn section_name(section: Section) -> &'static str {
    match section {
        Section::Frame => "Frame pacing",
        Section::Compute => "CPU & GPU",
        Section::Memory => "Memory",
        Section::Battery => "Battery",
    }
}

fn sections(selected: Section, scale: f32) -> Element<'static, Message> {
    let mut tabs = row![].spacing(2.0 * scale);
    for section in [
        Section::Frame,
        Section::Compute,
        Section::Memory,
        Section::Battery,
    ] {
        let active = section == selected;
        let icon = svg(svg::Handle::from_memory(section_icon(section, active)))
            .width(48.0 * scale)
            .height(48.0 * scale);
        let tab = button(container(icon).center(Fill))
            .on_press(Message::Performance(section))
            .padding(0)
            .width(110.0 * scale)
            .height(88.0 * scale)
            .style(move |_, status| button::Style {
                background: match status {
                    _ if active => Some(SELECTED.into()),
                    button::Status::Hovered | button::Status::Pressed => {
                        Some(color!(0x26262a).into())
                    }
                    _ => None,
                },
                border: border::rounded(24.0 * scale),
                ..button::Style::default()
            });
        tabs = tabs.push(
            tooltip(
                tab,
                copy(section_name(section), 24.0, INK, scale),
                tooltip::Position::Top,
            )
            .gap(8.0 * scale)
            .padding(8.0 * scale)
            .style(move |_| surface(SELECTED, 10.0 * scale)),
        );
    }
    container(tabs)
        .padding(6.0 * scale)
        .style(move |_| surface(TABS, 28.0 * scale))
        .into()
}

fn section_icon(section: Section, active: bool) -> Vec<u8> {
    let path = match section {
        Section::Frame => "M1 14h5l3-9 4 16 4-9h6",
        Section::Compute => "M5 5h14v14H5zM9 1v4m6-4v4m-6 14v4m6-4v4M1 9h4m-4 6h4m14-6h4m-4 6h4",
        Section::Memory => "M1 5h22v14H1zM5 8v8m5-8v8m4-8v8m5-8v8M5 19v3m5-3v3m4-3v3m5-3v3",
        Section::Battery => "M1 6h19v12H1zM23 9v6M5 9v6m4-6v6m4-6v6",
    };
    let ink = if active { "#f5f5f5" } else { "#b9b9bd" };
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="{path}" stroke="{ink}" stroke-width="1.6" fill="none" stroke-linecap="round" stroke-linejoin="round"/></svg>"#).into_bytes()
}

fn frame(pacing: &Pacing, scale: f32) -> Element<'_, Message> {
    let readings = row![
        metric(
            "Frame rate",
            pacing.fps.map(|fps| format!("{fps:.0} FPS")),
            MINT,
            scale
        ),
        metric(
            "Frame time",
            pacing.frame_ms.map(|ms| format!("{ms:.1} ms")),
            INK,
            scale
        ),
        metric(
            "1% low",
            pacing
                .tail
                .as_ref()
                .map(|tail| format!("{:.0} FPS", tail.low_fps)),
            MINT,
            scale
        ),
    ]
    .spacing(34.0 * scale);
    let title = row![
        value("Frame time", 32.0, INK, scale),
        Space::with_width(Fill),
        copy("Last 12 seconds", 28.0, MUTED, scale),
    ]
    .align_y(Vertical::Center);
    let mut legend = row![].height(34.0 * scale).align_y(Vertical::Center);
    if let Some(limit) = pacing.limit {
        let target = 1_000.0 / f32::from(limit);
        legend = legend.push(copy(
            format!("{limit} FPS limit · {target:.1} ms"),
            27.0,
            AMBER,
            scale,
        ));
    }
    if let Some(tail) = &pacing.tail {
        legend = legend.push(Space::with_width(Fill)).push(copy(
            format!("P99  {:.1} ms", tail.p99_ms),
            28.0,
            INK,
            scale,
        ));
    }
    let graph = card(
        column![title, chart::chart(pacing, scale), legend]
            .spacing(8.0 * scale)
            .padding([22.0 * scale, 34.0 * scale]),
        274.0,
        scale,
    );
    column![readings, Space::with_height(32.0 * scale), graph].into()
}

fn metric(
    label: &'static str,
    reading: Option<String>,
    ink: Color,
    scale: f32,
) -> Element<'static, Message> {
    let color = if reading.is_some() { ink } else { MUTED };
    column![
        copy(label, 32.0, MUTED, scale),
        value(
            reading.unwrap_or_else(|| "—".to_owned()),
            62.0,
            color,
            scale
        ),
    ]
    .spacing(10.0 * scale)
    .width(Fill)
    .into()
}

fn no_feed(game: bool, scale: f32) -> Element<'static, Message> {
    let context = if game {
        "No recent frame data for this game."
    } else {
        "No active game."
    };
    column![
        Space::with_height(10.0 * scale),
        card(
            column![
                value("Frame data unavailable", 50.0, INK, scale),
                Space::with_height(52.0 * scale),
                copy(context, 36.0, MUTED, scale),
                Space::with_height(37.0 * scale),
                copy(
                    "Device readings are in the other sections.",
                    36.0,
                    MUTED,
                    scale
                ),
            ]
            .padding([52.0 * scale, 40.0 * scale]),
            404.0,
            scale,
        ),
    ]
    .into()
}

fn processor(
    name: &'static str,
    readings: Processor,
    clock_label: &'static str,
    scale: f32,
) -> Element<'static, Message> {
    let headline = headline(
        copy(name, 36.0, INK, scale).font(SEMIBOLD).into(),
        readings.load.map(|load| format!("{load:.0}%")),
        ACCENT,
        50.0,
        scale,
    );
    let clock = readings.mhz.map(|mhz| {
        if mhz >= 1000.0 {
            format!("{:.1} GHz", mhz / 1000.0)
        } else {
            format!("{mhz:.0} MHz")
        }
    });
    card(
        column![
            headline,
            Space::with_height(28.0 * scale),
            track(readings.load.map(|load| load / 100.0), ACCENT, scale),
            Space::with_height(10.0 * scale),
            detail(clock_label, clock, 84.0, scale),
            detail("Temperature", temperature(readings.temp_c), 84.0, scale),
            detail(
                "Power",
                readings.watts.map(|watts| format!("{watts:.1} W")),
                84.0,
                scale
            ),
        ]
        .padding([24.0 * scale, 32.0 * scale]),
        434.0,
        scale,
    )
}

fn memory(memory: Memory, has_game: bool, scale: f32) -> Element<'static, Message> {
    let ram = capacity(memory.ram_used, memory.ram_total);
    let fraction = memory
        .ram_used
        .zip(memory.ram_total)
        .map(|(used, total)| used / total);
    let main = overview("System RAM", None, ram, fraction, LAVENDER, 46.0, scale);
    let gpu = match memory.gpu {
        Some(GpuMemory::Shared) => Some("Shared with system".to_owned()),
        Some(GpuMemory::Used(gib)) => Some(format!("{gib:.1} GiB")),
        None => None,
    };
    let game_rss = if has_game {
        memory.game_rss.map(|gib| format!("{gib:.1} GiB"))
    } else {
        Some(NOT_APPLICABLE.to_owned())
    };
    let swap = if memory.swap_total == Some(0.0) {
        Some("No swap configured".to_owned())
    } else {
        capacity(memory.swap_used, memory.swap_total)
    };
    column![
        main,
        detail_rows(
            [
                ("Game resident memory", game_rss),
                ("Swap used", swap),
                ("GPU memory", gpu),
            ],
            scale,
        ),
    ]
    .into()
}

fn battery(state: &Performance, scale: f32) -> Element<'static, Message> {
    let battery = state.battery;
    let percent = state.battery_percent();
    let main = overview(
        "Battery",
        Some(battery.status.map_or(NOT_REPORTED, Status::label)),
        percent.map(|percent| format!("{percent}%")),
        percent.map(|percent| f32::from(percent) / 100.0),
        AMBER,
        62.0,
        scale,
    );
    let discharge = match battery.status {
        Some(Status::Discharging) => battery.discharge_w.map(|watts| format!("{watts:.1} W")),
        Some(_) => Some(NOT_APPLICABLE.to_owned()),
        None => None,
    };
    let remaining = match battery.status {
        Some(Status::Discharging) => battery.remaining_s.map(|seconds| {
            let minutes = seconds.div_ceil(60);
            if minutes < 60 {
                format!("{minutes} min")
            } else {
                format!("{} h {} min", minutes / 60, minutes % 60)
            }
        }),
        Some(_) => Some(NOT_APPLICABLE.to_owned()),
        None => None,
    };
    column![
        main,
        detail_rows(
            [
                ("Discharge rate", discharge),
                ("Time remaining", remaining),
                ("Battery temperature", temperature(battery.temp_c)),
            ],
            scale,
        ),
    ]
    .into()
}

fn overview(
    title: &'static str,
    note: Option<&'static str>,
    reading: Option<String>,
    fraction: Option<f32>,
    ink: Color,
    reading_size: f32,
    scale: f32,
) -> Element<'static, Message> {
    let mut label = row![value(title, 38.0, INK, scale)].align_y(Vertical::Center);
    if let Some(note) = note {
        label = label
            .push(Space::with_width(70.0 * scale))
            .push(copy(note, 32.0, MUTED, scale));
    }
    card(
        column![
            container(headline(label.into(), reading, ink, reading_size, scale))
                .center_y(64.0 * scale),
            Space::with_height(42.0 * scale),
            track(fraction, ink, scale),
        ]
        .padding([20.0 * scale, 34.0 * scale]),
        178.0,
        scale,
    )
}

fn headline(
    label: Element<'static, Message>,
    reading: Option<String>,
    ink: Color,
    size: f32,
    scale: f32,
) -> Element<'static, Message> {
    let right = match reading {
        Some(reading) => value(reading, size, ink, scale),
        None => copy(NOT_REPORTED, 32.0, MUTED, scale),
    };
    row![label, Space::with_width(Fill), right]
        .align_y(Vertical::Center)
        .into()
}

fn track(fraction: Option<f32>, ink: Color, scale: f32) -> Element<'static, Message> {
    progress_bar(0.0..=1.0, fraction.unwrap_or(0.0))
        .height(10.0 * scale)
        .style(move |_| progress_bar::Style {
            background: OUTLINE.into(),
            bar: ink.into(),
            border: border::rounded(5.0 * scale),
        })
        .into()
}

fn capacity(used: Option<f32>, total: Option<f32>) -> Option<String> {
    match (used, total) {
        (Some(used), Some(total)) => Some(format!("{used:.1} / {} GiB", gib_total(total))),
        (Some(used), None) => Some(format!("{used:.1} GiB used")),
        (None, Some(total)) => Some(format!("{} GiB total", gib_total(total))),
        (None, None) => None,
    }
}

fn gib_total(gib: f32) -> String {
    format!("{gib:.1}").trim_end_matches(".0").to_owned()
}

fn temperature(temp: Option<f32>) -> Option<String> {
    temp.map(|celsius| format!("{celsius:.0} °C"))
}

fn detail_rows(rows: [(&'static str, Option<String>); 3], scale: f32) -> Element<'static, Message> {
    let mut list = column![].padding([4.0 * scale, 8.0 * scale]);
    for (index, (label, reading)) in rows.into_iter().enumerate() {
        if index > 0 {
            list = list.push(horizontal_rule(1).style(|_| rule::Style {
                color: OUTLINE,
                width: 1,
                radius: 0.0.into(),
                fill_mode: rule::FillMode::Full,
            }));
        }
        list = list.push(detail(label, reading, 79.0, scale));
    }
    list.into()
}

fn detail(
    label: &'static str,
    reading: Option<String>,
    height: f32,
    scale: f32,
) -> Element<'static, Message> {
    let right = match reading {
        Some(reading) => value(reading, 32.0, INK, scale),
        None => copy(NOT_REPORTED, 32.0, MUTED, scale),
    };
    row![
        copy(label, 30.0, MUTED, scale),
        Space::with_width(Fill),
        right
    ]
    .height(height * scale)
    .align_y(Vertical::Center)
    .into()
}

fn value<'a>(label: impl Into<Cow<'a, str>>, size: f32, ink: Color, scale: f32) -> Text<'a> {
    copy(label, size, ink, scale).font(SEMIBOLD)
}

fn copy<'a>(label: impl Into<Cow<'a, str>>, size: f32, ink: Color, scale: f32) -> Text<'a> {
    text(label.into()).size(size * scale).color(ink)
}

fn card<'a>(body: Column<'a, Message>, height: f32, scale: f32) -> Element<'a, Message> {
    container(body)
        .width(Fill)
        .height(height * scale)
        .style(move |_| surface(PANEL, 28.0 * scale))
        .into()
}

fn surface(fill: Color, radius: f32) -> container::Style {
    container::Style::from(fill).border(border::rounded(radius))
}
