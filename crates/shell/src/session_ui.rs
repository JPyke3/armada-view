use crate::style::{GAME_CONTROLS, INK, MUTED, OUTLINE, SHEET};
use crate::{motion, navigation, scroll, Message};
use iced::widget::text::Wrapping;
use iced::widget::{
    button, column, container, image, row, stack, text, tooltip, Button, Column, Space,
};
use iced::{border, color, Color, ContentFit, Element, Fill, Padding, Size, Vector};

pub(super) type SessionId = u64;

pub(super) struct Card<'a> {
    pub id: SessionId,
    pub label: &'a str,
    pub icon: Element<'static, Message>,
    pub preview: Option<image::Handle>,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Action {
    Browse(i32),
    Resume(SessionId),
    Close(SessionId),
    CloseAll,
    Home,
    ToggleOverview,
}

const OVERVIEW_BG: Color = color!(0x171719);
const TITLE_BAR: Color = color!(0x252527);
const CHIP: Color = color!(0x29292d);
const CLOSE: &str = r#"<path d="m7 7 10 10M17 7 7 17"/>"#;
const PREVIOUS: &str = r#"<path d="m14 5-7 7 7 7"/>"#;
const NEXT: &str = r#"<path d="m10 5 7 7-7 7"/>"#;
const HOME: &str = r#"<circle cx="12" cy="12" r="8.75" stroke-width="2.3"/>"#;
const OVERVIEW: &str = r##"<rect x="3.25" y="3.25" width="17.5" height="17.5" rx="2.5" fill="#f5f5f5" stroke-width="2.3"/>"##;
const CARD_WIDTH: f32 = 476.0;
const CARD_HEIGHT: f32 = 372.0;
const DOCK_TARGET: f32 = 64.0;

pub(super) fn overview<'a>(
    cards: Vec<Card<'a>>,
    selected: SessionId,
    size: Size,
) -> Element<'a, Message> {
    let u = 2.0 * navigation::scale(size);
    let selected = cards
        .iter()
        .position(|card| card.id == selected)
        .unwrap_or(0);
    let mut cards = cards.into_iter().skip(selected.saturating_sub(1));
    let previous = if selected > 0 { cards.next() } else { None };
    let current = cards.next();
    let next = cards.next();
    let has_cards = current.is_some();
    let current = match current {
        Some(card) => session_card(card, true, u),
        None => text("No running apps").size(20.0 * u).color(MUTED).into(),
    };
    let mut carousel = stack![container(current).center(Fill)];
    for (neighbor, direction) in [(previous, -1), (next, 1)] {
        if let Some(card) = neighbor {
            carousel = carousel.push(motion::slide(
                container(session_card(card, false, u)).center(Fill),
                Vector::new(direction as f32 * (CARD_WIDTH + 20.0) * u, 0.0),
            ));
            let left = direction < 0;
            let arrow = push(
                navigation::icon(if left { PREVIOUS } else { NEXT }, INK, 32.0 * u),
                Action::Browse(direction),
                Some(CHIP),
                16.0 * u,
            )
            .width(60.0 * u)
            .height(58.0 * u);
            let arrow = hint(arrow, if left { "Previous app" } else { "Next app" }, u);
            let inset = ((size.width - 620.0 * u) / 2.0).max(0.0) + 6.0 * u;
            carousel = carousel.push(if left {
                container(arrow)
                    .align_left(Fill)
                    .center_y(Fill)
                    .padding(Padding::ZERO.left(inset))
            } else {
                container(arrow)
                    .align_right(Fill)
                    .center_y(Fill)
                    .padding(Padding::ZERO.right(inset))
            });
        }
    }

    let close_all: Element<'a, Message> = if has_cards {
        push(
            text("Close all").size(16.0 * u),
            Action::CloseAll,
            Some(CHIP),
            22.0 * u,
        )
        .width(124.0 * u)
        .height(44.0 * u)
        .into()
    } else {
        Space::new(0, 0).into()
    };
    let footer = row![
        hint(nav_button(HOME, Action::Home, u), "Home", u),
        hint(
            nav_button(OVERVIEW, Action::ToggleOverview, u),
            "Overview",
            u
        ),
    ];
    container(column![
        container(carousel.width(Fill).height(CARD_HEIGHT * u))
            .align_bottom(Fill)
            .width(Fill),
        container(close_all)
            .center(Fill)
            .height(70.0 * u)
            .padding(Padding::ZERO.top(8.0 * u)),
        container(footer)
            .align_right(Fill)
            .height(52.0 * u)
            .padding(Padding::ZERO.right(16.0 * u))
            .style(|_| container::Style::from(SHEET)),
    ])
    .width(Fill)
    .height(Fill)
    .style(|_| container::Style::from(OVERVIEW_BG))
    .into()
}

pub(super) fn dock<'a>(cards: Vec<Card<'a>>, size: Size) -> Element<'a, Message> {
    if cards.is_empty() {
        return container(Space::new(0, 0)).width(Fill).height(Fill).into();
    }
    let u = 2.0 * navigation::scale(size);
    let extent = (cards.len() as f32 * DOCK_TARGET + (cards.len() - 1) as f32) * u;
    let mut items = Column::new();
    for (index, card) in cards.into_iter().enumerate() {
        if index > 0 {
            let line = container(Space::new(44.0 * u, u))
                .style(|_| container::Style::from(Color { a: 0.6, ..MUTED }));
            items = items.push(container(line).center_x(Fill));
        }
        let icon: Element<'a, Message> = card.icon;
        let resume = push(
            icon_box(icon, 32.0 * u),
            Action::Resume(card.id),
            None,
            14.0 * u,
        )
        .width(DOCK_TARGET * u)
        .height(DOCK_TARGET * u);
        items = items.push(tooltip(
            resume,
            text(card.label).size(16.0 * u),
            tooltip::Position::Left,
        ));
    }
    let available = (size.height - 2.0 * DOCK_TARGET * u).max(DOCK_TARGET * u);
    let items: Element<'a, Message> = if extent > available {
        scroll::vertical(items.into())
            .width(DOCK_TARGET * u)
            .height(available)
            .into()
    } else {
        items.width(DOCK_TARGET * u).into()
    };
    let rail = container(items).style(move |_| {
        container::Style::from(GAME_CONTROLS).border(border::rounded(border::left(16.0 * u)))
    });
    container(rail).align_right(Fill).center_y(Fill).into()
}

fn session_card<'a>(card: Card<'a>, active: bool, u: f32) -> Element<'a, Message> {
    let Card {
        id,
        label,
        icon,
        preview,
    } = card;
    let icon: Element<'a, Message> = icon;
    let mut title = row![].spacing(12.0 * u).align_y(iced::Center);
    let preview: Element<'a, Message> = match preview {
        Some(handle) => {
            title = title.push(icon_box(icon, 28.0 * u));
            image(handle)
                .width(Fill)
                .height(Fill)
                .content_fit(ContentFit::Contain)
                .into()
        }
        None => column![
            icon_box(icon, 68.0 * u),
            container(
                text(label)
                    .size(22.0 * u)
                    .align_x(iced::Center)
                    .wrapping(Wrapping::None)
            )
            .clip(true),
            text("No preview available").size(15.0 * u).color(MUTED),
        ]
        .align_x(iced::Center)
        .spacing(10.0 * u)
        .into(),
    };
    title = title.push(
        container(text(label).size(18.0 * u).wrapping(Wrapping::None))
            .width(Fill)
            .clip(true),
    );
    if active {
        title = title.push(hint(
            push(
                navigation::icon(CLOSE, MUTED, 24.0 * u),
                Action::Close(id),
                None,
                12.0 * u,
            )
            .width(54.0 * u)
            .height(Fill),
            "Close app",
            u,
        ));
    }
    let header = container(title)
        .center_y(55.0 * u)
        .padding(Padding::ZERO.left(17.0 * u))
        .style(move |_| {
            container::Style::from(TITLE_BAR).border(border::rounded(border::top(19.0 * u)))
        });
    let preview = container(preview).center(Fill).padding(8.0 * u);
    let body: Element<'a, Message> = if active {
        push(preview, Action::Resume(id), None, 19.0 * u)
            .width(Fill)
            .height(Fill)
            .into()
    } else {
        preview.into()
    };
    container(column![header, body])
        .width(CARD_WIDTH * u)
        .height(CARD_HEIGHT * u)
        .padding(u)
        .style(move |_| {
            container::Style::from(SHEET).border(border::rounded(20.0 * u).width(u).color(OUTLINE))
        })
        .into()
}

fn icon_box<'a>(icon: Element<'a, Message>, extent: f32) -> Element<'a, Message> {
    container(icon).center(extent).into()
}

fn nav_button<'a>(path: &str, action: Action, u: f32) -> Button<'a, Message> {
    push(
        navigation::icon(path, INK, 24.0 * u),
        action,
        None,
        14.0 * u,
    )
    .width(80.0 * u)
    .height(52.0 * u)
}

fn hint<'a>(control: Button<'a, Message>, label: &'static str, u: f32) -> Element<'a, Message> {
    tooltip(control, text(label).size(16.0 * u), tooltip::Position::Top).into()
}

fn push<'a>(
    content: impl Into<Element<'a, Message>>,
    action: Action,
    background: Option<Color>,
    radius: f32,
) -> Button<'a, Message> {
    button(container(content).center(Fill))
        .padding(0)
        .on_press(Message::SessionUi(action))
        .style(move |_, status| {
            let background = match status {
                button::Status::Pressed => Some(Color { a: 0.28, ..MUTED }),
                button::Status::Hovered => Some(Color { a: 0.16, ..MUTED }),
                _ => background,
            };
            button::Style {
                background: background.map(Into::into),
                border: border::rounded(radius),
                text_color: INK,
                ..button::Style::default()
            }
        })
}
