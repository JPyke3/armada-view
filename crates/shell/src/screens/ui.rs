use super::{Action, Message, ACCENT, INK, MUTED, OUTLINE, PANEL, SEMIBOLD};
use iced::alignment::Vertical;
use iced::widget::{
    button, column, container, horizontal_rule, row, rule, scrollable, svg, text, Space,
};
use iced::{border, color, Color, Element, Fill, Theme};

pub(super) const TILE: Color = color!(0x202023);
pub(super) const FIELD: Color = color!(0x28282c);
pub(super) const BACK: Color = color!(0x131315);

pub(super) type Ui<'a> = Element<'a, Message>;

pub(super) fn msg(action: Action) -> Message {
    Message::Control(action)
}

pub(super) fn label<'a>(value: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(value).font(SEMIBOLD).size(32).color(INK)
}

pub(super) fn muted<'a>(value: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(value).size(28).color(MUTED)
}

pub(super) fn note<'a>(value: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    muted(value).size(24)
}

pub(super) fn alert<'a>(value: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(value).size(26).color(color!(0xffb5a7))
}

pub(super) fn heading<'a>(value: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    label(value).size(50)
}

pub(super) fn section<'a>(value: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    label(value).size(24).color(MUTED)
}

pub(super) fn icon(path: &str, size: u16) -> Ui<'static> {
    icon_ink(path, size, INK)
}

pub(super) fn icon_ink(path: &str, size: u16, ink: Color) -> Ui<'static> {
    let data = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="{path}" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"##
    );
    svg(svg::Handle::from_memory(data.into_bytes()))
        .width(size)
        .height(size)
        .style(move |_, _| svg::Style { color: Some(ink) })
        .into()
}

pub(super) fn divider<'a>() -> Ui<'a> {
    horizontal_rule(2)
        .style(|_| rule::Style {
            color: OUTLINE,
            width: 2,
            radius: 0.0.into(),
            fill_mode: rule::FillMode::Full,
        })
        .into()
}

pub(super) fn card(_: &Theme) -> container::Style {
    container::Style::default()
        .background(TILE)
        .border(border::rounded(22))
}

pub(super) fn action<'a>(name: impl text::IntoFragment<'a>, press: Option<Action>) -> Ui<'a> {
    push(name, press.map(msg), false)
}

pub(super) fn push<'a>(
    name: impl text::IntoFragment<'a>,
    press: Option<Message>,
    selected: bool,
) -> Ui<'a> {
    button(container(text(name).size(29).font(SEMIBOLD)).center_y(Fill))
        .height(78)
        .padding([0, 22])
        .on_press_maybe(press)
        .style(move |_, status| button_style(status, selected, true))
        .into()
}

pub(super) fn button_style(status: button::Status, selected: bool, filled: bool) -> button::Style {
    use button::Status::{Active, Disabled, Hovered, Pressed};
    let background = match (selected, status, filled) {
        (_, Disabled, true) => Some(TILE),
        (_, Disabled | Active, false) => None,
        (true, Pressed, _) => Some(ACCENT),
        (true, _, _) => Some(INK),
        (false, Pressed, _) => Some(OUTLINE),
        (false, Hovered, _) => Some(FIELD),
        (false, Active, true) => Some(TILE),
    };
    button::Style {
        background: background.map(Into::into),
        text_color: if status == Disabled {
            MUTED
        } else if selected {
            BACK
        } else {
            INK
        },
        border: border::rounded(16),
        ..button::Style::default()
    }
}

pub(super) fn entry<'a>(
    name: impl text::IntoFragment<'a>,
    value: impl text::IntoFragment<'a>,
    press: Option<Action>,
) -> Ui<'a> {
    let available = press.is_some();
    column![
        button(
            container(
                row![
                    label(name),
                    Space::with_width(Fill),
                    muted(value),
                    if available {
                        icon("m9 6 6 6-6 6", 30)
                    } else {
                        Space::with_width(0).into()
                    }
                ]
                .align_y(Vertical::Center)
                .spacing(10)
            )
            .center_y(Fill)
        )
        .width(Fill)
        .height(98)
        .padding([0, 24])
        .on_press_maybe(press.map(msg))
        .style(|_, status| button_style(status, false, false)),
        divider(),
    ]
    .into()
}

pub(super) fn toggle<'a>(name: &'a str, checked: bool, press: Option<Action>) -> Ui<'a> {
    let toggle = container(
        row![
            Space::with_width(if checked { Fill } else { 0.into() }),
            container(Space::new(32, 32)).style(move |_| container::Style::default()
                .background(if checked { BACK } else { INK })
                .border(border::rounded(16))),
            Space::with_width(if checked { 0.into() } else { Fill }),
        ]
        .height(32),
    )
    .width(82)
    .height(44)
    .padding(6)
    .style(move |_| {
        container::Style::default()
            .background(if checked { INK } else { color!(0x46464b) })
            .border(border::rounded(24))
    });
    column![
        button(
            container(row![label(name), Space::with_width(Fill), toggle].align_y(Vertical::Center))
                .center_y(Fill)
        )
        .width(Fill)
        .height(93)
        .padding([0, 24])
        .on_press_maybe(press.map(msg))
        .style(|_, status| button_style(status, false, false)),
        divider(),
    ]
    .into()
}

pub(super) fn list<'a>(content: iced::widget::Column<'a, Message>) -> Ui<'a> {
    scrollable(content.width(Fill))
        .height(Fill)
        .width(Fill)
        .into()
}

pub(super) fn modal<'a>(title: impl text::IntoFragment<'a>, content: Ui<'a>) -> Ui<'a> {
    container(
        column![
            row![
                label(title).size(43),
                Space::with_width(Fill),
                action("Cancel", Some(Action::Dismiss))
            ]
            .align_y(Vertical::Center),
            content,
        ]
        .spacing(14),
    )
    .height(Fill)
    .width(Fill)
    .padding([18, 30])
    .style(|_| {
        container::Style::default()
            .background(PANEL)
            .border(border::rounded(28).width(2).color(OUTLINE))
    })
    .into()
}

pub(super) fn empty<'a>(title: &'a str, detail: &'a str) -> Ui<'a> {
    container(column![label(title), muted(detail)].spacing(12).padding(28))
        .width(Fill)
        .style(card)
        .into()
}
