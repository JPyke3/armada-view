mod chart;

use super::telemetry::{GpuMemory, Pacing};
use super::{Overlay, Performance};
use crate::{motion, navigation::Action, scroll::pages::Pages, Message};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{button, column, container, row, stack, text, Space};
use iced::{border, color, font, Color, Element, Fill, FillPortion, Font, Length, Size, Vector};
use std::time::Instant;

const FIELD: Color = color!(0x0d141c);
const PANEL: Color = color!(0x20252c);
const CORE: Color = color!(0x161d24);
const LABEL: Color = color!(0x92979c);
const VALUE: Color = color!(0xdbdee3);
const REGULAR: Font = Font::with_name("Nunito Sans");
const BOLD: Font = Font {
    weight: font::Weight::Bold,
    ..REGULAR
};

type Tile<'a> = Element<'a, Message>;

impl Performance {
    pub fn view(&self, size: Size) -> Tile<'_> {
        let u = (size.width / 376.0).min(size.height / 327.0);
        let overlay = self.overlay;
        let s = Layout { u, overlay };
        let pad = 11.0 * u;
        let compact = overlay == Overlay::Cores;
        let detail = matches!(overlay, Overlay::Cores | Overlay::System);
        let stride = (size.width - 2.0 * pad).max(1.0);
        let position = self.position.at(self.page(), Instant::now());
        let body = if detail && position > 0.0 && position < 1.0 {
            stack![
                motion::slide(
                    self.body(Overlay::Cores, u),
                    Vector::new(-position * stride, 0.0)
                ),
                motion::slide(
                    self.body(Overlay::System, u),
                    Vector::new((1.0 - position) * stride, 0.0)
                ),
            ]
            .into()
        } else {
            let visible = if detail {
                if position >= 1.0 {
                    Overlay::System
                } else {
                    Overlay::Cores
                }
            } else {
                overlay
            };
            self.body(visible, u)
        };
        let surface = Pages {
            position,
            count: if detail { 2 } else { 1 },
            stride,
        }
        .surface(body, Message::PerformanceSwipe);
        let mut page = column![
            s.selector()
                .height(if compact { 39.0 * u } else { 44.0 * u }),
            surface
        ]
        .spacing(pad)
        .align_x(Horizontal::Center);
        if detail {
            page = page.push(s.pager());
        }
        container(page)
            .padding(pad)
            .width(Fill)
            .height(Fill)
            .style(|_| container::background(FIELD))
            .into()
    }

    fn body(&self, overlay: Overlay, u: f32) -> Tile<'_> {
        let s = Layout { u, overlay };
        let gap = if overlay == Overlay::Summary {
            11.0
        } else {
            5.5
        } * u;
        let pacing = self.pacing.as_ref();
        let fps = || pacing.and_then(|p| p.fps).map(|v| format!("{v:.0}"));
        let cpu = self.device.cpu;
        let gpu = self.device.gpu;
        let memory = self.device.memory;
        let battery = || self.battery.percent.map(|v| format!("{v}%"));
        let power = || self.battery.discharge_w.map(|v| format!("{v:.1} W"));
        let time = || {
            self.battery
                .remaining_s
                .map(|t| format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60))
        };
        let ram = || memory.ram_used.map(gib);
        let vram = || {
            memory.gpu.map(|value| match value {
                GpuMemory::Shared => "Shared".to_owned(),
                GpuMemory::Used(n) => gib(n),
            })
        };
        match overlay {
            Overlay::Off => Space::new(Fill, Fill).into(),
            Overlay::Fps => s.tile("FPS", fps()),
            Overlay::Summary => column![
                row![s.tile("FPS", fps()), s.frametime(pacing)]
                    .spacing(gap)
                    .height(Fill),
                row![
                    s.tile("CPU Usage", percent(cpu.load)),
                    s.tile("GPU Usage", percent(gpu.load)),
                    s.tile("Battery level", battery())
                ]
                .spacing(gap)
                .height(Fill),
                row![
                    s.tile("Power Consumption", power()),
                    s.tile("Remaining time", time())
                ]
                .spacing(gap)
                .height(Fill),
            ]
            .spacing(gap)
            .into(),
            Overlay::Details => column![
                row![s.tile("FPS", fps()), s.frametime(pacing)]
                    .spacing(gap)
                    .height(Fill),
                row![
                    s.tile("CPU Usage", percent(cpu.load)),
                    s.portion("CPU Temperature", temperature(cpu.temp_c), 135),
                    s.wide("CPU Clock", clock(cpu.mhz))
                ]
                .spacing(gap)
                .height(Fill),
                row![
                    s.tile("GPU Usage", percent(gpu.load)),
                    s.portion("GPU Temperature", temperature(gpu.temp_c), 135),
                    s.wide("GPU Clock", clock(gpu.mhz))
                ]
                .spacing(gap)
                .height(Fill),
                row![
                    s.tile("Battery", battery()),
                    s.tile("RAM Usage", ram()),
                    s.tile("VRAM Usage", vram())
                ]
                .spacing(gap)
                .height(Fill),
            ]
            .spacing(gap)
            .into(),
            Overlay::Cores => {
                let cores = |start: usize| {
                    let mut cards = row![].spacing(gap).height(FillPortion(51));
                    for index in start..start + 4 {
                        let core = self.device.cores[index];
                        let values = column![
                            s.label(format!("CPU{index}")),
                            s.value(percent(core.and_then(|v| v.load))),
                            s.value(clock(core.and_then(|v| v.mhz))),
                        ];
                        cards = cards.push(s.card(values, CORE, Fill));
                    }
                    cards
                };
                column![
                    row![s.tile("FPS", fps()), s.frametime(pacing)]
                        .spacing(gap)
                        .height(FillPortion(32)),
                    row![
                        s.tile("GPU Usage", percent(gpu.load)),
                        s.wide("GPU Clock", clock(gpu.mhz)),
                        s.tile("GPU Temperature", temperature(gpu.temp_c))
                    ]
                    .spacing(gap)
                    .height(FillPortion(32)),
                    row![
                        s.tile("CPU Usage", percent(cpu.load)),
                        s.wide("CPU Clock", clock(cpu.mhz)),
                        s.tile("CPU Temperature", temperature(cpu.temp_c))
                    ]
                    .spacing(gap)
                    .height(FillPortion(32)),
                    cores(0),
                    cores(4),
                ]
                .spacing(gap)
                .into()
            }
            Overlay::System => column![
                row![
                    s.tile("Battery", battery()),
                    s.tile("Pwr Consumpt.", power()),
                    s.tile("Remaining time", time())
                ]
                .spacing(gap)
                .height(Fill),
                row![s.tile("VRAM Usage", vram()), s.tile("RAM Usage", ram())]
                    .spacing(gap)
                    .height(Fill),
                row![
                    s.tile(
                        "Display Refresh Rate",
                        pacing.and_then(|p| p.refresh_hz).map(|v| v.to_string())
                    ),
                    s.tile(
                        "Upscaler",
                        pacing.and_then(|p| p.upscaler).map(str::to_owned)
                    )
                ]
                .spacing(gap)
                .height(Fill),
                row![
                    s.tile("Download", self.device.traffic.map(|t| rate(t.down))),
                    s.tile("Upload", self.device.traffic.map(|t| rate(t.up)))
                ]
                .spacing(gap)
                .height(Fill),
            ]
            .spacing(gap)
            .into(),
        }
    }
}

#[derive(Clone, Copy)]
struct Layout {
    u: f32,
    overlay: Overlay,
}

impl Layout {
    fn selector(self) -> iced::widget::Container<'static, Message> {
        let u = self.u;
        let mut tabs = row![].spacing(3.0 * u);
        for (label, target) in [
            ("OFF", Overlay::Off),
            ("1", Overlay::Fps),
            ("2", Overlay::Summary),
            ("3", Overlay::Details),
            ("4", Overlay::Cores),
        ] {
            let active = self.overlay == target
                || (target == Overlay::Cores && self.overlay == Overlay::System);
            let label = text(label)
                .size(16.5 * u)
                .font(if active { BOLD } else { REGULAR })
                .color(if active { FIELD } else { LABEL });
            tabs = tabs.push(
                button(
                    container(label)
                        .padding(iced::Padding::ZERO.top(1.6 * u))
                        .center(Fill),
                )
                .padding(0)
                .width(Fill)
                .height(Fill)
                .on_press(match (self.overlay, target) {
                    (Overlay::Off, Overlay::Off) => Message::Navigate(Action::Close),
                    (Overlay::Cores, Overlay::Cores) => Message::Performance(Overlay::System),
                    _ => Message::Performance(target),
                })
                .style(move |_, _| button::Style {
                    background: active.then_some(Color::WHITE.into()),
                    border: border::rounded(8.0 * u),
                    ..Default::default()
                }),
            );
        }
        container(tabs).style(move |_| surface(PANEL, 5.5 * u))
    }

    fn pager(self) -> Tile<'static> {
        let u = self.u;
        let dot = |target| {
            let active = self.overlay == target;
            let diameter = if active { 11.0 * u } else { 8.0 * u };
            let mark = container(Space::new(diameter, diameter))
                .style(move |_| surface(if active { Color::WHITE } else { LABEL }, diameter));
            button(container(mark).center(Fill))
                .padding(0)
                .width(18.0 * u)
                .height(22.0 * u)
                .on_press(Message::Performance(target))
                .style(|_, _| button::Style::default())
        };
        container(row![dot(Overlay::Cores), dot(Overlay::System)])
            .style(move |_| surface(PANEL, 8.0 * u))
            .into()
    }

    fn sizes(self) -> (f32, f32, f32) {
        match self.overlay {
            Overlay::Fps => (27.5, 85.5, 22.0),
            Overlay::Summary => (11.0, 22.5, 11.0),
            Overlay::Cores => (6.6, 11.5, 8.0),
            _ => (8.3, 19.5, 8.5),
        }
    }

    fn label(self, value: impl Into<String>) -> Tile<'static> {
        let px = self.sizes().0 * self.u;
        text(value.into())
            .font(REGULAR)
            .size(px)
            .line_height(iced::Pixels(1.4 * px))
            .color(LABEL)
            .into()
    }

    fn value(self, value: Option<String>) -> Tile<'static> {
        let px = self.sizes().1 * self.u;
        text(value.unwrap_or_else(|| "-".into()))
            .size(px)
            .font(BOLD)
            .line_height(iced::Pixels(if self.overlay == Overlay::Fps {
                px
            } else {
                1.16 * px
            }))
            .wrapping(text::Wrapping::None)
            .color(VALUE)
            .into()
    }

    fn card<'a>(self, body: impl Into<Tile<'a>>, color: Color, width: Length) -> Tile<'a> {
        let (.., inset) = self.sizes();
        container(body)
            .padding(
                iced::Padding::ZERO
                    .left(inset * self.u)
                    .right(inset * self.u)
                    .top(
                        match self.overlay {
                            Overlay::Fps => 7.0,
                            Overlay::Summary => 4.0,
                            Overlay::Cores => 1.8,
                            _ => 3.4,
                        } * self.u,
                    ),
            )
            .width(width)
            .height(Fill)
            .align_y(Vertical::Center)
            .clip(true)
            .style(move |_| surface(color, 5.5 * self.u))
            .into()
    }

    fn tile(self, label: &str, value: Option<String>) -> Tile<'static> {
        self.portion(label, value, 100)
    }

    fn wide(self, label: &str, value: Option<String>) -> Tile<'static> {
        self.portion(
            label,
            value,
            if self.overlay == Overlay::Cores {
                212
            } else {
                171
            },
        )
    }

    fn portion(self, label: &str, value: Option<String>, width: u16) -> Tile<'static> {
        self.card(
            column![self.label(label), self.value(value)],
            PANEL,
            FillPortion(width),
        )
    }

    fn frametime(self, pacing: Option<&Pacing>) -> Tile<'_> {
        let compact = self.overlay == Overlay::Cores;
        let summary = self.overlay == Overlay::Summary;
        let (label, size, pad) = self.sizes();
        let ms = pacing
            .and_then(|p| p.frame_ms)
            .map(|v| format!("{v:.1} ms"));
        let mut contents =
            row![container(column![self.label("Frametime"), self.value(ms)]).center_y(Fill)]
                .align_y(Vertical::Center);
        if !summary {
            let mut readouts = row![].spacing(8.0 * self.u);
            let frames = pacing
                .into_iter()
                .flat_map(|p| p.history.iter().filter_map(|s| s.ms));
            for (caption, value) in [
                ("min", frames.clone().reduce(f32::min)),
                ("max", frames.reduce(f32::max)),
            ] {
                readouts = readouts.push(column![
                    text(caption)
                        .font(REGULAR)
                        .color(LABEL)
                        .size(label * 0.8 * self.u),
                    text(value.map_or_else(|| "-".into(), |v| format!("{v:.1}")))
                        .font(REGULAR)
                        .size(if compact {
                            11.0 * self.u
                        } else {
                            size * 0.59 * self.u
                        })
                        .color(VALUE)
                ]);
            }
            contents =
                contents
                    .push(container(readouts).padding(
                        iced::Padding::ZERO.top(if compact { 1.0 } else { 7.0 } * self.u),
                    ));
        }
        if let Some(pacing) = pacing {
            let trace = chart::chart(pacing, self.u);
            contents = contents.push(
                container(trace)
                    .height(Fill)
                    .width(Fill)
                    .align_y(Vertical::Bottom)
                    .padding(iced::Padding::ZERO.bottom(pad * self.u)),
            );
        }
        self.card(
            contents.spacing(8.0 * self.u).height(Fill),
            PANEL,
            FillPortion(if summary { 210 } else { 314 }),
        )
    }
}

fn surface(color: Color, radius: f32) -> container::Style {
    container::Style {
        background: Some(color.into()),
        border: border::rounded(radius),
        ..Default::default()
    }
}

fn percent(v: Option<f32>) -> Option<String> {
    v.map(|n| format!("{n:.0}%"))
}
fn clock(v: Option<f32>) -> Option<String> {
    v.map(|n| format!("{n:.0} MHz"))
}
fn temperature(v: Option<f32>) -> Option<String> {
    v.map(|n| format!("{n:.0} °C"))
}
fn gib(v: f32) -> String {
    format!("{v:.1} GiB")
}
fn rate(v: f32) -> String {
    if v >= 1000.0 {
        format!("{:.1} MB/s", v / 1000.0)
    } else {
        format!("{v:.0} KB/s")
    }
}
