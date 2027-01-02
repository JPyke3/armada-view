use super::{Drag, TOUCH_SLOP};
use crate::motion::Tween;
use iced::widget::canvas::{
    self,
    event::{Event, Status},
    Geometry,
};
use iced::{keyboard, mouse, touch, Point, Rectangle, Renderer, Theme};
use std::time::Instant;

#[derive(Debug, Clone, Copy)]
pub(crate) enum Swipe {
    Move(f32),
    Cancel,
    Snap(usize),
    Tap(Point),
    Down,
    Back,
}

#[derive(Default)]
pub(crate) struct Position {
    held: Option<f32>,
    snap: Tween,
}

impl Position {
    pub fn at(&self, selected: usize, now: Instant) -> f32 {
        self.held.unwrap_or_else(|| {
            if self.snap.running(now) {
                self.snap.value(now, true)
            } else {
                selected as f32
            }
        })
    }

    pub fn animate(&self, now: Instant) -> bool {
        self.held.is_none() && self.snap.running(now)
    }

    pub fn follow(&mut self, position: f32) {
        self.held = Some(position);
    }

    pub fn settle(&mut self, selected: usize, to: usize) {
        let now = Instant::now();
        let from = self.at(selected, now);
        self.held = None;
        self.snap = Tween::default();
        if from != to as f32 {
            self.snap.start(from, to as f32, now, 205);
        }
    }
}

pub(crate) struct Pages {
    pub position: f32,
    pub count: usize,
    pub stride: f32,
}

#[derive(Default)]
pub(crate) struct Contact(Option<Pan>);

struct Pan {
    origin: Point,
    page: f32,
    drag: Drag,
    axis: Option<Axis>,
}

enum Axis {
    Horizontal,
    Vertical,
}

impl Pages {
    pub fn surface<'a, Message: 'a>(
        self,
        content: impl Into<iced::Element<'a, Message>>,
        on_swipe: fn(Swipe) -> Message,
    ) -> iced::Element<'a, Message> {
        use iced::{
            widget::{stack, Canvas},
            Element, Fill,
        };
        let gestures: Element<'_, Swipe> = Canvas::new(self).width(Fill).height(Fill).into();
        stack![content.into(), gestures.map(on_swipe)]
            .width(Fill)
            .height(Fill)
            .into()
    }

    fn limit(&self, page: f32) -> f32 {
        page.clamp(0.0, self.count.saturating_sub(1) as f32)
    }

    fn step(&self, direction: f32) -> Swipe {
        Swipe::Snap(self.limit(self.position.round() + direction.signum()) as usize)
    }
}

impl canvas::Program<Swipe> for Pages {
    type State = Contact;

    fn update(
        &self,
        state: &mut Contact,
        event: Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (Status, Option<Swipe>) {
        use keyboard::key::Named;
        use touch::Event::*;
        let ignored = (Status::Ignored, None);
        let emit = |swipe| (Status::Captured, Some(swipe));
        let now = Instant::now();
        let (position, lifted) = match event {
            Event::Touch(FingerPressed { position, .. }) if bounds.contains(position) => {
                state.0 = Some(Pan {
                    origin: position,
                    page: self.position,
                    drag: Drag::new(position.x, now),
                    axis: None,
                });
                return (Status::Captured, None);
            }
            Event::Touch(FingerMoved { position, .. }) => (position, false),
            Event::Touch(FingerLifted { position, .. }) => (position, true),
            Event::Touch(FingerLost { .. }) if state.0.take().is_some() => {
                return emit(Swipe::Cancel);
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                let (x, y) = match delta {
                    mouse::ScrollDelta::Lines { x, y } | mouse::ScrollDelta::Pixels { x, y } => {
                        (x, y)
                    }
                };
                let delta = if x.abs() > y.abs() { x } else { y };
                if delta != 0.0 && self.count > 1 {
                    return emit(self.step(-delta));
                }
                return ignored;
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(key),
                ..
            }) => {
                return match key {
                    Named::Escape => emit(Swipe::Back),
                    Named::ArrowLeft => emit(self.step(-1.0)),
                    Named::ArrowRight => emit(self.step(1.0)),
                    _ => ignored,
                };
            }
            _ => return ignored,
        };
        let Some(pan) = state.0.as_mut() else {
            return ignored;
        };
        let delta = position - pan.origin;
        if pan.axis.is_none() && delta.x.abs().max(delta.y.abs()) > TOUCH_SLOP {
            pan.axis = Some(if delta.x.abs() > delta.y.abs() {
                Axis::Horizontal
            } else {
                Axis::Vertical
            });
        }
        if self.count > 1 && matches!(pan.axis, Some(Axis::Horizontal)) {
            pan.drag.move_to(position.x, now);
            let page = self.limit(pan.page - delta.x / self.stride);
            if !lifted {
                return emit(Swipe::Move(page));
            }
            let velocity = pan.drag.release(now).speed;
            let projected = (velocity * 0.16 / self.stride).clamp(-1.0, 1.0);
            state.0 = None;
            return emit(Swipe::Snap(self.limit(page + projected).round() as usize));
        }
        if lifted {
            let axis = pan.axis.take();
            state.0 = None;
            match axis {
                Some(Axis::Vertical) if delta.y > bounds.height * 0.22 => return emit(Swipe::Down),
                None if bounds.contains(position) => {
                    return emit(Swipe::Tap(position - iced::Vector::new(bounds.x, bounds.y)));
                }
                _ => {}
            }
        }
        (Status::Captured, None)
    }

    fn draw(
        &self,
        _: &Contact,
        _: &Renderer,
        _: &Theme,
        _: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canvas::Program;
    use touch::Event::*;

    fn dispatch(pages: &Pages, contact: &mut Contact, event: Event) -> Option<Swipe> {
        pages
            .update(
                contact,
                event,
                Rectangle::new(Point::new(10.0, 50.0), iced::Size::new(800.0, 600.0)),
                mouse::Cursor::Available(Point::new(100.0, 150.0)),
            )
            .1
    }

    #[test]
    fn pages_follow_the_finger_before_snapping_and_never_tap_on_release() {
        let pages = Pages {
            position: 0.0,
            count: 2,
            stride: 400.0,
        };
        let mut contact = Contact::default();
        let id = touch::Finger(1);
        let mut send = |event| dispatch(&pages, &mut contact, Event::Touch(event));
        let at = |x| Point::new(x, 240.0);
        send(FingerPressed {
            id,
            position: at(600.0),
        });
        for (x, page) in [(500.0, 0.25), (300.0, 0.75), (100.0, 1.0)] {
            assert!(
                matches!(send(FingerMoved { id, position: at(x) }), Some(Swipe::Move(p)) if p == page)
            );
        }
        assert!(matches!(
            send(FingerLifted {
                id,
                position: at(100.0)
            }),
            Some(Swipe::Snap(1))
        ));
        send(FingerPressed {
            id,
            position: at(600.0),
        });
        send(FingerMoved {
            id,
            position: at(300.0),
        });
        assert!(matches!(
            send(FingerLifted {
                id,
                position: at(600.0)
            }),
            Some(Swipe::Snap(0))
        ));
    }

    #[test]
    fn cancelling_a_drag_does_not_select_or_resume_a_card() {
        let pages = Pages {
            position: 1.0,
            count: 3,
            stride: 400.0,
        };
        let mut contact = Contact::default();
        let id = touch::Finger(1);
        let mut send = |event| dispatch(&pages, &mut contact, Event::Touch(event));
        let position = Point::new(500.0, 250.0);
        send(FingerPressed {
            id,
            position: Point::new(150.0, 250.0),
        });
        send(FingerMoved { id, position });
        assert!(matches!(
            send(FingerLost { id, position }),
            Some(Swipe::Cancel)
        ));
        assert!(send(FingerLifted { id, position }).is_none());
        send(FingerPressed { id, position });
        assert!(
            matches!(send(FingerLifted { id, position }), Some(Swipe::Tap(p)) if p == Point::new(490.0, 200.0))
        );
    }

    #[test]
    fn wheel_scroll_snaps_one_page_and_stops_at_the_ends() {
        let mut pages = Pages {
            position: 1.0,
            count: 3,
            stride: 400.0,
        };
        let mut contact = Contact::default();
        let wheel = |y| {
            Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Lines { x: 0.0, y },
            })
        };
        assert!(matches!(
            dispatch(&pages, &mut contact, wheel(-1.0)),
            Some(Swipe::Snap(2))
        ));
        assert!(matches!(
            dispatch(&pages, &mut contact, wheel(1.0)),
            Some(Swipe::Snap(0))
        ));
        pages.position = 0.0;
        assert!(matches!(
            dispatch(&pages, &mut contact, wheel(1.0)),
            Some(Swipe::Snap(0))
        ));
    }
}
