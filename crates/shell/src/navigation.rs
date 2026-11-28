mod touch;

use crate::style::{ACCENT, INK, OUTLINE, PANEL, SEMIBOLD};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{button, column, container, row, stack, text, Button, Space};
use iced::{border, color, Border, Color, Element, Fill};

const DRAWER_INSET: u16 = 36;
const DRAWER_WIDTH: u16 = 536;
const DRAWER_PADDING: u16 = 24;
const CONTROL_INSET: u16 = DRAWER_INSET + DRAWER_PADDING;
const CONTROL_WIDTH: u16 = 204;
const CONTROL_HEIGHT: u16 = 136;
const ITEM_SPACING: u16 = 16;
const DESTINATION_HEIGHT: u16 = 112;
pub const CAPTION_RIGHT_INSET: f32 = (CONTROL_INSET + CONTROL_WIDTH + 24) as f32;
pub const MENU_HEIGHT_INSET: f32 = (CONTROL_INSET + CONTROL_HEIGHT + 16) as f32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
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

#[derive(Clone, Copy)]
pub enum Navigation {
    Viewing(Screen),
    Choosing(Screen),
}

#[derive(Clone, Copy, Debug)]
pub enum Action {
    Open,
    Close,
    Select(Screen),
}

impl Default for Navigation {
    fn default() -> Self {
        Self::Viewing(Screen::Game)
    }
}

impl Navigation {
    pub fn screen(self) -> Screen {
        match self {
            Self::Viewing(screen) | Self::Choosing(screen) => screen,
        }
    }

    pub fn is_viewing(self, screen: Screen) -> bool {
        matches!(self, Self::Viewing(current) if current == screen)
    }

    pub fn update(&mut self, action: Action) {
        *self = match (*self, action) {
            (Self::Viewing(screen), Action::Open) => Self::Choosing(screen),
            (Self::Choosing(screen), Action::Close) => Self::Viewing(screen),
            (Self::Choosing(_), Action::Select(screen)) => Self::Viewing(screen),
            _ => *self,
        };
    }

    pub fn view<'a, Message: 'a>(
        self,
        content: Element<'a, Message>,
        on_action: impl Fn(Action) -> Message + 'a,
    ) -> Element<'a, Message> {
        let overlay = match self {
            Self::Viewing(_) => affordance(),
            Self::Choosing(screen) => drawer(screen),
        };
        stack![content, touch::single_contact(overlay).map(on_action)]
            .width(Fill)
            .height(Fill)
            .into()
    }
}

fn affordance<'a>() -> Element<'a, Action> {
    let stroke = || icon_part(28, 3, ACCENT);
    let menu_icon = column![stroke(), stroke(), stroke()].spacing(5);
    let label = row![menu_icon, text("Menu").size(34).font(SEMIBOLD)]
        .align_y(Vertical::Center)
        .spacing(14);
    let menu = button(container(label).center(Fill))
        .on_press(Action::Open)
        .width(CONTROL_WIDTH)
        .height(CONTROL_HEIGHT)
        .padding(0)
        .style(|_, status| control_style(status, false));

    container(menu)
        .width(Fill)
        .height(Fill)
        .padding(CONTROL_INSET)
        .align_x(Horizontal::Right)
        .align_y(Vertical::Bottom)
        .into()
}

fn drawer<'a>(screen: Screen) -> Element<'a, Action> {
    let dim =
        container(Space::new(Fill, Fill)).style(|_| container::Style::from(color!(0x070b12, 0.52)));
    let close = button(container(text("Close").size(34).font(SEMIBOLD)).center(Fill))
        .on_press(Action::Close)
        .width(CONTROL_WIDTH)
        .height(CONTROL_HEIGHT)
        .padding(0)
        .style(|_, status| control_style(status, false));
    let destinations = column![
        destination(Screen::Game, screen),
        destination(Screen::Apps, screen),
        destination(Screen::Performance, screen),
        destination(Screen::Settings, screen),
    ]
    .spacing(ITEM_SPACING);
    let panel = container(
        column![
            text("Switch screen").size(40).font(SEMIBOLD).color(INK),
            destinations,
            container(close)
                .width(Fill)
                .align_x(Horizontal::Right)
                .padding(iced::Padding::ZERO.top(8)),
        ]
        .spacing(ITEM_SPACING),
    )
    .padding(DRAWER_PADDING)
    .width(Fill)
    .style(|_| {
        container::Style::from(PANEL).border(Border {
            color: OUTLINE,
            width: 1.0,
            radius: 14.0.into(),
        })
    });
    let outside = row![
        dismiss(),
        column![dismiss(), panel, dismiss().height(DRAWER_INSET)]
            .width(DRAWER_WIDTH)
            .height(Fill),
        dismiss().width(DRAWER_INSET),
    ]
    .width(Fill)
    .height(Fill);
    stack![dim, outside].width(Fill).height(Fill).into()
}

fn dismiss<'a>() -> Button<'a, Action> {
    button(Space::new(Fill, Fill))
        .on_press(Action::Close)
        .padding(0)
        .style(|_, _| button::Style::default())
}

fn destination<'a>(screen: Screen, current: Screen) -> Element<'a, Action> {
    let selected = screen == current;
    let (rail, marker): (Element<'_, _>, Element<'_, _>) = if selected {
        (
            icon_part(6, 68, ACCENT),
            text("Current").size(25).font(SEMIBOLD).color(ACCENT).into(),
        )
    } else {
        (Space::with_width(6).into(), Space::with_width(0).into())
    };
    let icon_color = if selected { ACCENT } else { INK };
    let contents = row![
        rail,
        container(screen_icon(screen, icon_color)).center(36),
        text(screen.label()).size(38).font(SEMIBOLD),
        Space::with_width(Fill),
        marker,
    ]
    .spacing(18)
    .align_y(Vertical::Center)
    .padding(iced::Padding::ZERO.right(22));
    button(container(contents).center_y(Fill))
        .on_press(Action::Select(screen))
        .width(Fill)
        .height(DESTINATION_HEIGHT)
        .padding(0)
        .style(move |_, status| control_style(status, selected))
        .into()
}

fn screen_icon<'a>(screen: Screen, color: Color) -> Element<'a, Action> {
    match screen {
        Screen::Game => column![
            container(Space::new(30, 21)).style(move |_| container::Style::default()
                .border(border::rounded(3).width(3).color(color))),
            icon_part(14, 3, color),
        ]
        .spacing(4)
        .align_x(Horizontal::Center)
        .into(),
        Screen::Apps => {
            let pair = || row![icon_part(13, 13, color), icon_part(13, 13, color)].spacing(5);
            column![pair(), pair()].spacing(5).into()
        }
        Screen::Performance => row![
            icon_part(7, 12, color),
            icon_part(7, 22, color),
            icon_part(7, 32, color),
        ]
        .spacing(5)
        .align_y(Vertical::Bottom)
        .into(),
        Screen::Settings => {
            let slider = |inset| {
                stack![
                    container(icon_part(32, 3, color)).center_y(Fill),
                    row![Space::with_width(inset), icon_part(6, 9, color)],
                ]
                .height(9)
            };
            column![slider(7), slider(20), slider(13)].spacing(2).into()
        }
    }
}

fn icon_part<'a>(width: u16, height: u16, color: Color) -> Element<'a, Action> {
    container(Space::new(width, height))
        .style(move |_| container::Style::from(color).border(border::rounded(2)))
        .into()
}

fn control_style(status: button::Status, selected: bool) -> button::Style {
    let background = match (selected, status) {
        (true, button::Status::Pressed) => color!(0x38658d),
        (true, _) => color!(0x254868),
        (false, button::Status::Pressed) => color!(0x3c5875),
        (false, _) => color!(0x25364a),
    };
    button::Style {
        background: Some(background.into()),
        text_color: INK,
        border: Border {
            color: if selected { color!(0x4c7ca3) } else { OUTLINE },
            width: 1.0,
            radius: 10.0.into(),
        },
        ..button::Style::default()
    }
}
