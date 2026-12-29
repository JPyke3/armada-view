mod touch;
pub(super) use touch::single_contact;

use crate::motion;
use crate::style::{ACCENT, GAME_CONTROLS, INK, MUTED, OUTLINE, PANEL, SELECTED, SEMIBOLD, SHEET};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{button, column, container, horizontal_rule, row, rule, stack, text, Space};
use iced::{border, Color, Element, Fill, Padding, Size, Vector};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Screen {
    #[default]
    Game,
    Apps,
    Performance,
    Settings,
}

impl Screen {
    pub fn tab_position(self) -> Option<f32> {
        TABS.iter()
            .position(|&(screen, _)| screen == self)
            .map(|index| index as f32)
    }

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
    pub sheet_lift: f32,
    pub page_offset: f32,
    pub tab_position: f32,
}

impl Navigation {
    pub fn view<'a, Message: Clone + 'a>(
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
            sheet_lift,
            page_offset,
            tab_position,
        } = frame;
        let scale = scale(size);
        let sheet_open = sheet.is_some();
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
        .width(CORNER * scale)
        .height(CORNER * scale)
        .padding(0)
        .style(move |_, status| button::Style {
            border: border::rounded(border::top_left(28.0 * scale))
                .width(if sheet_open { 1 } else { 0 })
                .color(OUTLINE),
            ..button_style(status, Some(if sheet_open { PANEL } else { GAME_CONTROLS }))
        });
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
            let inset = INSET * scale;
            let switches: Element<'_, Message> = match footer {
                Footer::Back => button(container(icon(BACK, INK, 52.0 * scale)).center(Fill))
                    .on_press(on_action(Action::Back))
                    .width(112.0 * scale)
                    .height(112.0 * scale)
                    .padding(0)
                    .style(move |_, status| button::Style {
                        border: border::rounded(20.0 * scale),
                        ..button_style(status, Some(PANEL))
                    })
                    .into(),
                Footer::Tabs => tabs(tab_position, size.width, scale, &on_action),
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
            let page = container(sheet)
                .width(Fill)
                .height(Fill)
                .padding(Padding::ZERO.top(22.0 * scale).left(inset).right(inset))
                .clip(true);
            let sheet = container(column![
                motion::slide(page, Vector::new(page_offset * 104.0 * scale, 0.0)),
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
            let top = if fullscreen { 0.0 } else { status_height(size) };
            let lift = sheet_lift * (size.height - top);
            layers = layers.push(
                column![
                    Space::with_height(top),
                    motion::slide(sheet, Vector::new(0.0, lift))
                ]
                .height(Fill),
            );
        }
        layers.push(corner).width(Fill).height(Fill).into()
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

const CORNER: f32 = 128.0;
const INSET: f32 = 56.0;
const TAB_HEIGHT: f32 = 120.0;
const TAB_GAP: f32 = 12.0;
const TABS: [(Screen, &str); 3] = [
    (Screen::Apps, APPS),
    (Screen::Performance, PULSE),
    (Screen::Settings, SETTINGS),
];

fn tabs<'a, Message: Clone + 'a>(
    position: f32,
    width: f32,
    scale: f32,
    on_action: &impl Fn(Action) -> Message,
) -> Element<'a, Message> {
    let gap = TAB_GAP * scale;
    let available = width - (2.0 * INSET + CORNER) * scale;
    let tab_width = (available + gap) / TABS.len() as f32 - gap;
    let highlight = container(Space::new(tab_width, TAB_HEIGHT * scale))
        .style(move |_| container::Style::from(SELECTED).border(border::rounded(18.0 * scale)));
    let rail = row![Space::with_width(position * (tab_width + gap)), highlight];
    let buttons = row(TABS.iter().enumerate().map(|(index, &(screen, path))| {
        let active = (position - index as f32).abs() < 0.5;
        let label = row![
            icon(path, if active { ACCENT } else { MUTED }, 44.0 * scale),
            text(screen.label())
                .size(30.0 * scale)
                .font(SEMIBOLD)
                .color(INK)
        ]
        .spacing(16.0 * scale)
        .align_y(Vertical::Center);
        button(container(label).center(Fill))
            .on_press(on_action(Action::Select(screen)))
            .width(tab_width)
            .height(TAB_HEIGHT * scale)
            .padding(0)
            .style(move |_, status| button::Style {
                border: border::rounded(18.0 * scale),
                ..button_style(status, None)
            })
            .into()
    }))
    .spacing(gap);
    stack![rail, buttons].width(Fill).into()
}

fn button_style(status: button::Status, background: Option<Color>) -> button::Style {
    let fill = match status {
        button::Status::Pressed | button::Status::Hovered => Some(match background {
            Some(_) => OUTLINE,
            None => Color { a: 0.14, ..MUTED },
        }),
        _ => background,
    };
    button::Style {
        background: fill.map(Into::into),
        text_color: INK,
        ..button::Style::default()
    }
}

pub fn icon<'a, Message: 'a>(shape: &str, ink: Color, size: f32) -> Element<'a, Message> {
    let [r, g, b, _] = ink.into_rgba8();
    let data = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#{r:02x}{g:02x}{b:02x}" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">{shape}</svg>"##
    );
    crate::icons::icon(data.as_bytes(), size)
}

const APPS: &str = r#"<path d="M3 3h6v6H3zm12 0h6v6h-6zM3 15h6v6H3zm12 0h6v6h-6z"/>"#;
const PULSE: &str = r#"<path d="M2 13h5l3-8 4 14 3-6h5"/>"#;
const SETTINGS: &str = r#"<path d="M3 7h5m5 0h8M3 17h9m5 0h4M8 4.5h5v5H8zm4 10h5v5h-5z"/>"#;
const CLOSE: &str = r#"<path d="m6 6 12 12M18 6 6 18"/>"#;
const BACK: &str = r#"<path d="m12 4-8 8 8 8M4 12h16"/>"#;

#[test]
fn close_icon_is_inside_its_touch_target_on_each_panel() {
    use iced::advanced::{layout, mouse, renderer, widget::Tree, Layout};
    use iced::{Point, Rectangle, Renderer, Theme};
    use iced_tiny_skia::graphics::Viewport;
    use resvg::tiny_skia::{Mask, Pixmap};

    for (w, h) in [(1240, 1080), (1280, 960), (1024, 768), (960, 720)] {
        let factor = scale(Size::new(w as f32, h as f32));
        let viewport = Viewport::with_physical_size(Size::new(w, h), factor.into());
        let size = viewport.logical_size();
        let bounds = Rectangle::new(Point::ORIGIN, size);
        let mut renderer = Renderer::Secondary(iced_tiny_skia::Renderer::new(
            iced::Font::DEFAULT,
            iced::Pixels(16.0),
        ));
        let view = Navigation::view(
            Frame {
                artwork: Space::new(Fill, Fill).into(),
                status: Space::new(0, 0).into(),
                sheet: Some(Space::new(Fill, Fill).into()),
                footer: Footer::Tabs,
                footer_content: None,
                fullscreen: false,
                size,
                sheet_lift: 0.0,
                page_offset: 0.0,
                tab_position: 0.0,
            },
            |action| action,
        );
        let widget = view.as_widget();
        let mut tree = Tree::new(widget);
        let node = widget.layout(&mut tree, &renderer, &layout::Limits::new(Size::ZERO, size));
        widget.draw(
            &tree,
            &mut renderer,
            &Theme::Dark,
            &renderer::Style::default(),
            Layout::new(&node),
            mouse::Cursor::Unavailable,
            &bounds,
        );
        let Renderer::Secondary(mut renderer) = renderer else {
            unreachable!()
        };
        let mut pixels = Pixmap::new(w, h).unwrap();
        renderer.draw::<&str>(
            &mut pixels.as_mut(),
            &mut Mask::new(w, h).unwrap(),
            &viewport,
            &[bounds],
            Color::BLACK,
            &[],
        );
        let inset = (64.0 * factor).round() as u32;
        assert!(
            pixels.pixel(w - inset, h - inset).unwrap().red() > 150,
            "missing close icon at {w}x{h}"
        );
    }
}
