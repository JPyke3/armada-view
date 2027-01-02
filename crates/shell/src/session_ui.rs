use crate::icons::{self, Icon};
use crate::scroll::pages::Pages;
use crate::style::{
    FIELD as OVERVIEW_BG, GAME_CONTROLS, INK, MUTED, OUTLINE, PANEL as TITLE_BAR, SELECTED as CHIP,
    SHEET,
};
use crate::{motion, navigation, scroll, session_bar, Message};
use iced::widget::text::Wrapping;
use iced::widget::{
    button, column, container, image, row, stack, text, tooltip, Button, Column, Space,
};
use iced::{border, Color, ContentFit, Element, Fill, Padding, Point, Rectangle, Size, Vector};

pub(super) type SessionId = u64;

pub(super) struct Card<'a> {
    pub id: SessionId,
    pub label: &'a str,
    pub icon: Element<'static, Message>,
    pub preview: Option<image::Handle>,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Action {
    Select(SessionId),
    Resume(SessionId),
    Close(SessionId),
    CloseAll,
    Home,
    ToggleOverview,
}

const CARD_WIDTH: f32 = 430.0;
const CARD_HEIGHT: f32 = 372.0;
const DOCK_TARGET: f32 = 64.0;

struct Placement {
    index: usize,
    bounds: Rectangle,
    scale: f32,
}

fn placements(size: Size, count: usize, position: f32) -> Vec<Placement> {
    let u = 2.0 * navigation::scale(size);
    let width = CARD_WIDTH * u;
    let height = size.height - (70.0 + session_bar::HEIGHT / 2.0) * u;
    let center = position.round() as usize;
    let mut cards = Vec::new();
    for index in center.saturating_sub(3)..(center + 4).min(count) {
        let delta = index as f32 - position;
        let depth = delta.abs();
        let x =
            depth.min(0.5) + 0.22 * (depth - 0.5).clamp(0.0, 0.5) + 0.12 * (depth - 1.0).max(0.0);
        let scale = u * (1.0 - 0.10 * depth.min(3.0));
        let extent = Size::new(CARD_WIDTH * scale, CARD_HEIGHT * scale);
        let origin = Point::new(
            (size.width - extent.width) / 2.0 + delta.signum() * x * width,
            (height - extent.height) / 2.0,
        );
        cards.push(Placement {
            index,
            bounds: Rectangle::new(origin, extent),
            scale,
        });
    }
    cards.sort_by(|a, b| b.scale.total_cmp(&a.scale));
    cards
}

pub(super) fn tap(
    size: Size,
    apps: &[crate::session::App],
    position: f32,
    point: Point,
) -> Option<Action> {
    let card = placements(size, apps.len(), position)
        .into_iter()
        .find(|card| card.bounds.contains(point))?;
    let id = apps[card.index].id;
    let close = card.index == position.round() as usize
        && point.x >= card.bounds.x + card.bounds.width - 55.0 * card.scale
        && point.y < card.bounds.y + 56.0 * card.scale;
    Some(if close {
        Action::Close(id)
    } else {
        Action::Resume(id)
    })
}

pub(super) fn overview<'a>(
    apps: &'a [crate::session::App],
    catalog: &'a crate::apps::Apps,
    position: f32,
    size: Size,
) -> Element<'a, Message> {
    let u = 2.0 * navigation::scale(size);
    let count = apps.len();
    let mut carousel = stack![].width(Fill).height(Fill);
    for placement in placements(size, count, position).into_iter().rev() {
        let i = placement.index;
        let card = catalog.session_card(&apps[i]);
        let offset = Vector::new(placement.bounds.x, placement.bounds.y);
        carousel = carousel.push(motion::slide(
            container(session_card(
                card,
                i == position.round() as usize,
                placement.scale,
            ))
            .width(Fill)
            .height(Fill),
            offset,
        ));
    }
    let carousel = Pages {
        position,
        count,
        stride: CARD_WIDTH * u,
    }
    .surface(carousel, Message::OverviewSwipe);
    let close_all = push(
        text("Close all").size(16.0 * u),
        Action::CloseAll,
        Some(CHIP),
        22.0 * u,
    )
    .width(124.0 * u)
    .height(44.0 * u);
    let footer = row![
        nav_button(Icon::Overview, Action::ToggleOverview, u),
        nav_button(Icon::Home, Action::Home, u),
    ];
    container(column![
        carousel,
        container(close_all).center(Fill).height(70.0 * u),
        container(container(footer).style(|_| container::Style::from(iced::color!(0x070707))))
            .align_right(Fill)
            .style(|_| container::Style::from(Color::BLACK)),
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
        id: _,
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
        title = title.push(
            container(icons::icon(Icon::Close, MUTED, 24.0 * u))
                .width(54.0 * u)
                .height(Fill)
                .align_x(iced::Center)
                .align_y(iced::Center),
        );
    }
    let header = container(title)
        .center_y(55.0 * u)
        .padding(Padding::ZERO.left(17.0 * u))
        .style(move |_| {
            container::Style::from(TITLE_BAR).border(border::rounded(border::top(19.0 * u)))
        });
    let preview = container(preview).center(Fill).padding(8.0 * u);
    container(column![header, preview])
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

fn nav_button<'a>(symbol: Icon, action: Action, u: f32) -> Button<'a, Message> {
    push(
        icons::icon(symbol, INK, session_bar::ICON_SIZE * u / 2.0),
        action,
        None,
        14.0 * u,
    )
    .width(session_bar::TARGET_WIDTH * u / 2.0)
    .height(session_bar::HEIGHT * u / 2.0)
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
                button::Status::Hovered if background.is_some() => Some(Color { a: 0.16, ..MUTED }),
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

#[test]
fn taps_target_the_front_card_or_the_visible_part_of_its_neighbour() {
    let apps = [10, 20, 30].map(|id| crate::session::App {
        id,
        desktop_id: String::new(),
        label: String::new(),
        preview: None,
    });
    for size in [
        Size::new(1240.0, 1080.0),
        Size::new(960.0, 720.0),
        Size::new(1280.0, 800.0),
    ] {
        let center = Point::new(size.width / 2.0, size.height * 0.4);
        let u = 2.0 * navigation::scale(size);
        let hit = |dx, dy| tap(size, &apps, 1.0, center + Vector::new(dx * u, dy * u));
        assert!(matches!(hit(0.0, 0.0), Some(Action::Resume(20))));
        assert!(matches!(hit(-150.0, 0.0), Some(Action::Resume(20))));
        assert!(matches!(hit(-240.0, 0.0), Some(Action::Resume(10))));
        assert!(matches!(hit(240.0, 0.0), Some(Action::Resume(30))));
        assert!(matches!(hit(186.0, -163.0), Some(Action::Close(20))));
    }
}
