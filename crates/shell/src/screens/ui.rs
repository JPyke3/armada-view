use super::{Action, Message, ACCENT, INK, MUTED, OUTLINE, PANEL, SEMIBOLD};
use iced::alignment::Vertical;
use iced::widget::{button, column, container, horizontal_rule, row, rule, svg, text, Space};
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

pub(super) fn section<'a>(symbol: Icon, value: impl text::IntoFragment<'a>) -> Ui<'a> {
    row![
        icon_ink(symbol.path(), 27, MUTED),
        label(value).size(24).color(MUTED)
    ]
    .align_y(Vertical::Center)
    .spacing(11)
    .into()
}

#[derive(Clone, Copy)]
pub(super) enum Icon {
    Sun,
    Moon,
    Display,
    Window,
    Gamepad,
    Aim,
    Gyro,
    Swipe,
    Lighting,
    Gauge,
    Sliders,
    Fan,
    Temperature,
    Cpu,
    Gpu,
    Layers,
    Folder,
    Terminal,
    Usb,
    Touch,
    Download,
    File,
    Copy,
    Reset,
    Trash,
    Radio(bool),
}

impl Icon {
    fn path(self) -> &'static str {
        match self {
            Self::Sun => "M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19m0-14-1.5 1.5m-11 11L5 19 M16 12a4 4 0 1 0-8 0 4 4 0 0 0 8 0Z",
            Self::Moon => "M20.5 15A9 9 0 0 1 9 3.5 9 9 0 1 0 20.5 15Z",
            Self::Display => "M2 4h20v13H2z M12 17v4m-5 0h10",
            Self::Window => "M3 4h18v16H3z M3 9h18M6 6.5h.2m3 0h.2",
            Self::Gamepad => "M7 7h10c3 0 4 5 5 8s-1 5-3 3l-3-3H8l-3 3c-2 2-4 0-3-3s2-8 5-8Z M7 9v5m-2.5-2.5h5m6.5-1h.2m3 2h.2",
            Self::Aim => "M21 12a9 9 0 1 0-18 0 9 9 0 0 0 18 0Z M12 2v5m0 10v5M2 12h5m10 0h5",
            Self::Gyro => "M22 12c0 3-4 5-10 5S2 15 2 12s4-5 10-5 10 2 10 5Z M7 18c-2-2 0-6 3-9s7-5 9-3 0 6-3 9-7 5-9 3Z",
            Self::Swipe => "M3 6v12m18-6H7m4-4-4 4 4 4",
            Self::Lighting => "M12 2l1.8 6.2L20 10l-6.2 1.8L12 18l-1.8-6.2L4 10l6.2-1.8L12 2Z M20 16v6m-3-3h6",
            Self::Gauge => "M4 19a10 10 0 1 1 16 0H4Z M12 15l4-5m-4 5h.1",
            Self::Sliders => "M3 6h4m4 0h10M7 4v4m4-4v4M3 12h10m4 0h4m-8-2v4m4-4v4M3 18h4m4 0h10M7 16v4m4-4v4",
            Self::Fan => "M12 12C3 9 6 1 12 2c5 1 5 6 0 10Zm0 0c8-6 13 1 9 6-4 3-8 0-9-6Zm0 0c1 9-7 12-10 7-2-5 4-7 10-7Z",
            Self::Temperature => "M10 14V5a2 2 0 0 1 4 0v9a4 4 0 1 1-4 0Z M12 10v8",
            Self::Cpu => "M6 6h12v12H6z M9 9h6v6H9z M9 3v3m6-3v3m-6 12v3m6-3v3M3 9h3m-3 6h3m12-6h3m-3 6h3",
            Self::Gpu => "M2 6h18v12H2z M20 8h2v12m-18-2v3h9v-3 M15 12a3 3 0 1 0-6 0 3 3 0 0 0 6 0Z",
            Self::Layers => "m12 3 9 5-9 5-9-5 9-5Z M3 12l9 5 9-5 M3 16l9 5 9-5",
            Self::Folder => "M3 5h7l2 3h9v11H3z",
            Self::Terminal => "M3 5h18v14H3z M7 9l3 3-3 3m6 0h4",
            Self::Usb => "M12 20V3m-3 3 3-3 3 3m-3 9-5-3V8m5 9 5-4v-3 M10 20a2 2 0 1 0 4 0 2 2 0 0 0-4 0Z M16 8h2v2h-2z M6 6h2v2H6z",
            Self::Touch => "M8 8a4 4 0 1 1 8 0m-6 5V8a2 2 0 0 1 4 0v5h3c2 0 3 1 3 3l-1 5h-8l-4-5a2 2 0 0 1 3-3Z",
            Self::Download => "M12 3v12m-4-4 4 4 4-4M4 16v4h16v-4",
            Self::File => "M5 3h9l5 5v13H5z M14 3v5h5M8 12h8m-8 4h8",
            Self::Copy => "M8 8h12v12H8z M16 8V4H4v12h4",
            Self::Reset => "M4 11a8 8 0 1 1 2 7m-2-13v6h6",
            Self::Trash => "M4 6h16m-14 0 1 14h10l1-14M9 6V3h6v3m-5 4v6m4-6v6",
            Self::Radio(false) => "M21 12a9 9 0 1 0-18 0 9 9 0 0 0 18 0Z",
            Self::Radio(true) => "M21 12a9 9 0 1 0-18 0 9 9 0 0 0 18 0Z M8 12l3 3 5-6",
        }
    }
}

pub(super) fn row_label<'a>(symbol: Icon, name: impl text::IntoFragment<'a>) -> Ui<'a> {
    row![icon_ink(symbol.path(), 34, MUTED), label(name)]
        .align_y(Vertical::Center)
        .spacing(16)
        .into()
}

pub(super) fn rail_error(failed: bool, message: &'static str) -> Ui<'static> {
    container(alert(if failed { message } else { "" }))
        .clip(true)
        .height(34)
        .into()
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
    symbol: Icon,
    name: impl text::IntoFragment<'a>,
    value: impl text::IntoFragment<'a>,
    press: Option<Action>,
) -> Ui<'a> {
    let available = press.is_some();
    column![
        button(
            container(
                row![
                    row_label(symbol, name),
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

pub(super) fn toggle<'a>(
    symbol: Icon,
    name: &'a str,
    checked: bool,
    press: Option<Action>,
) -> Ui<'a> {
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
            container(
                row![row_label(symbol, name), Space::with_width(Fill), toggle]
                    .align_y(Vertical::Center)
            )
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
    crate::scroll::vertical(content.width(Fill).into())
        .height(Fill)
        .width(Fill)
        .into()
}

pub(super) fn modal<'a>(title: impl text::IntoFragment<'a>, content: Ui<'a>) -> Ui<'a> {
    modal_frame(title, "Cancel", content)
}

pub(super) fn editor<'a>(title: impl text::IntoFragment<'a>, content: Ui<'a>) -> Ui<'a> {
    modal_frame(title, "Close", content)
}

fn modal_frame<'a>(
    title: impl text::IntoFragment<'a>,
    dismiss: &'static str,
    content: Ui<'a>,
) -> Ui<'a> {
    container(
        column![
            row![
                label(title).size(43),
                Space::with_width(Fill),
                action(dismiss, Some(Action::Dismiss))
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
