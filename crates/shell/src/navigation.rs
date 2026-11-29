mod touch;

use crate::style::{INK, MUTED, OUTLINE, PANEL, SHEET};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{
    button, column, container, horizontal_rule, row, rule, stack, svg, tooltip, Space,
};
use iced::{border, color, Color, Element, Fill, Padding, Size};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Screen {
    #[default]
    Game,
    Apps,
    Performance,
    Settings,
}

impl Screen {
    pub fn label(self) -> &'static str {
        match self {
            Self::Game => "Game",
            Self::Apps => "Apps",
            Self::Performance => "Performance",
            Self::Settings => "Settings",
        }
    }
}

#[derive(Default)]
pub struct Navigation(Screen);

#[derive(Clone, Copy, Debug)]
pub enum Action {
    Open,
    Close,
    Select(Screen),
    Back,
}

impl Navigation {
    pub fn screen(&self) -> Screen {
        self.0
    }

    pub fn update(&mut self, action: Action) {
        self.0 = match action {
            Action::Open if self.0 == Screen::Game => Screen::Apps,
            Action::Close => Screen::Game,
            Action::Select(screen) if self.0 != Screen::Game => screen,
            _ => self.0,
        };
    }
}

#[derive(Clone, Copy, Default)]
pub enum Footer {
    #[default]
    Tabs,
    Back,
}

pub struct Frame<'a, Message> {
    pub artwork: Element<'a, Message>,
    pub status: Element<'a, Message>,
    pub sheet: Option<Element<'a, Message>>,
    pub footer: Footer,
    pub footer_content: Option<Element<'a, Message>>,
    pub fullscreen: bool,
    pub size: Size,
}

impl Navigation {
    pub fn view<'a, Message: Clone + 'a>(
        &self,
        frame: Frame<'a, Message>,
        on_action: impl Fn(Action) -> Message,
    ) -> Element<'a, Message> {
        let Frame {
            artwork,
            status,
            sheet,
            footer,
            footer_content,
            fullscreen,
            size,
        } = frame;
        let scale = scale(size);
        let corner = button(
            container(icon(
                if sheet.is_some() { CLOSE } else { SETTINGS },
                INK,
                54.0 * scale,
            ))
            .center(Fill),
        )
        .on_press(on_action(if sheet.is_some() {
            Action::Close
        } else {
            Action::Open
        }))
        .width(128.0 * scale)
        .height(128.0 * scale)
        .padding(0)
        .style(move |_, status| button::Style {
            border: border::rounded(border::top_left(48.0 * scale))
                .width(1)
                .color(OUTLINE),
            ..button_style(status, false)
        });
        let corner = tooltip(
            corner,
            if sheet.is_some() {
                "Close controls"
            } else {
                "Open controls"
            },
            tooltip::Position::Top,
        );
        let corner = container(corner)
            .width(Fill)
            .height(Fill)
            .align_x(Horizontal::Right)
            .align_y(Vertical::Bottom);

        let mut layers = stack![artwork];
        if !fullscreen {
            layers = layers.push(status);
        }
        if let Some(sheet) = sheet {
            let inset = 56.0 * scale;
            let switches: Element<'_, Message> = match footer {
                Footer::Back => icon_button(BACK, "Back", false, scale, on_action(Action::Back)),
                Footer::Tabs => container(
                    row![
                        icon_button(
                            APPS,
                            "Apps",
                            self.0 == Screen::Apps,
                            scale,
                            on_action(Action::Select(Screen::Apps))
                        ),
                        icon_button(
                            PULSE,
                            "Performance",
                            self.0 == Screen::Performance,
                            scale,
                            on_action(Action::Select(Screen::Performance))
                        ),
                        icon_button(
                            SETTINGS,
                            "Settings",
                            self.0 == Screen::Settings,
                            scale,
                            on_action(Action::Select(Screen::Settings))
                        ),
                    ]
                    .spacing(6.0 * scale),
                )
                .padding(6.0 * scale)
                .style(move |_| container::Style::from(PANEL).border(border::rounded(32.0 * scale)))
                .into(),
            };
            let buttons = match footer_content {
                Some(content) => row![switches, content]
                    .spacing(32.0 * scale)
                    .padding(Padding::ZERO.right(90.0 * scale)),
                None => row![switches],
            }
            .align_y(Vertical::Center);
            let footer = column![
                horizontal_rule(1).style(|_| rule::Style {
                    color: OUTLINE,
                    width: 1,
                    radius: 0.0.into(),
                    fill_mode: rule::FillMode::Full
                }),
                container(buttons).center_y(Fill),
            ]
            .height(166.0 * scale)
            .padding(Padding::ZERO.left(inset).right(inset));
            let sheet = container(column![
                container(sheet)
                    .width(Fill)
                    .height(Fill)
                    .padding(Padding::ZERO.top(22.0 * scale).left(inset).right(inset))
                    .clip(true),
                footer,
            ])
            .width(Fill)
            .height(Fill)
            .style(move |_| {
                let radius = if fullscreen { 0.0 } else { 40.0 * scale };
                container::Style::from(SHEET).border(
                    border::rounded(border::Radius::new(0).top(radius))
                        .width(2.0 * scale)
                        .color(OUTLINE),
                )
            });
            layers = layers.push(
                column![
                    Space::with_height(if fullscreen { 0.0 } else { status_height(size) }),
                    sheet
                ]
                .height(Fill),
            );
        }
        touch::single_contact(layers.push(corner).width(Fill).height(Fill).into())
    }
}

pub fn scale(size: Size) -> f32 {
    (size.width / 1240.0)
        .min(size.height / 1080.0)
        .clamp(0.4, 1.6)
}

pub fn status_height(size: Size) -> f32 {
    112.0 * scale(size)
}

fn icon_button<'a, Message: Clone + 'a>(
    path: &str,
    label: &'static str,
    selected: bool,
    scale: f32,
    action: Message,
) -> Element<'a, Message> {
    let ink = if selected { SHEET } else { MUTED };
    tooltip(
        button(container(icon(path, ink, 54.0 * scale)).center(Fill))
            .on_press(action)
            .width(104.0 * scale)
            .height(98.0 * scale)
            .padding(0)
            .style(move |_, status| button::Style {
                border: border::rounded(28.0 * scale),
                ..button_style(status, selected)
            }),
        label,
        tooltip::Position::Top,
    )
    .into()
}

fn button_style(status: button::Status, selected: bool) -> button::Style {
    let fill = match (selected, status) {
        (true, button::Status::Pressed) => color!(0xd2d2d4),
        (true, _) => INK,
        (false, button::Status::Pressed | button::Status::Hovered) => OUTLINE,
        (false, _) => PANEL,
    };
    button::Style {
        background: Some(fill.into()),
        text_color: if selected { SHEET } else { INK },
        ..button::Style::default()
    }
}

pub fn icon<'a, Message: 'a>(shape: &str, ink: Color, size: f32) -> Element<'a, Message> {
    let [r, g, b, _] = ink.into_rgba8();
    let data = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#{r:02x}{g:02x}{b:02x}" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">{shape}</svg>"##
    );
    svg(svg::Handle::from_memory(data.into_bytes()))
        .width(size)
        .height(size)
        .into()
}

const APPS: &str = r#"<path d="M3 3h6v6H3zm12 0h6v6h-6zM3 15h6v6H3zm12 0h6v6h-6z"/>"#;
const PULSE: &str = r#"<path d="M2 13h5l3-8 4 14 3-6h5"/>"#;
const SETTINGS: &str = r#"<path d="M3 7h5m5 0h8M3 17h9m5 0h4M8 4.5h5v5H8zm4 10h5v5h-5z"/>"#;
const CLOSE: &str = r#"<path d="m6 6 12 12M18 6 6 18"/>"#;
const BACK: &str = r#"<path d="m12 4-8 8 8 8M4 12h16"/>"#;
