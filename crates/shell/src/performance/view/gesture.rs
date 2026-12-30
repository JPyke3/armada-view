use super::Overlay;
use crate::{
    navigation::{Action, Screen},
    Message,
};
use iced::widget::canvas::{
    self,
    event::{Event, Status},
    Geometry,
};
use iced::{keyboard, mouse, touch, Point, Rectangle, Renderer, Theme};

pub(super) struct Swipe(pub Overlay);

impl canvas::Program<Message> for Swipe {
    type State = Option<Point>;

    fn update(
        &self,
        start: &mut Self::State,
        event: Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (Status, Option<Message>) {
        let ignored = (Status::Ignored, None);
        let close = Some(Message::Navigate(Action::Close));
        let position = match event {
            Event::Touch(touch::Event::FingerPressed { position, .. })
                if bounds.contains(position) =>
            {
                *start = Some(position);
                return (Status::Captured, None);
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if cursor.is_over(bounds) =>
            {
                *start = cursor.position();
                return (Status::Captured, None);
            }
            Event::Touch(touch::Event::FingerLifted { position, .. }) => Some(position),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => cursor.position(),
            Event::Touch(touch::Event::FingerLost { .. }) => {
                *start = None;
                return ignored;
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            }) => return (Status::Captured, close),
            _ => return ignored,
        };
        let Some((from, to)) = start.take().zip(position) else {
            return ignored;
        };
        let delta = to - from;
        let message = if delta.y > bounds.height * 0.22 && delta.y > delta.x.abs() {
            Some(Message::Navigate(Action::Select(Screen::Apps)))
        } else if delta.x.abs() > bounds.width * 0.13 && delta.x.abs() > delta.y.abs() {
            match (self.0, delta.x.is_sign_negative()) {
                (Overlay::Cores, true) => Some(Message::Performance(Overlay::System)),
                (Overlay::System, false) => Some(Message::Performance(Overlay::Cores)),
                _ => None,
            }
        } else if self.0 == Overlay::Off && delta.x.abs().max(delta.y.abs()) < bounds.width * 0.03 {
            close
        } else {
            None
        };
        (Status::Captured, message)
    }

    fn draw(
        &self,
        _: &Self::State,
        _: &Renderer,
        _: &Theme,
        _: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        Vec::new()
    }
}
