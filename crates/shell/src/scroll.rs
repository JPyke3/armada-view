pub(crate) mod pages;

use crate::style::OUTLINE;
use iced::advanced::widget::{operation, tree, Id, Operation, Tree};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Shell, Widget};
use iced::time::{Duration, Instant};
use iced::widget::scrollable::{self, AbsoluteOffset, RelativeOffset};
use iced::{
    border, event, touch, window, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme,
    Vector,
};
use std::cell::Cell;
use std::rc::Rc;

const TOUCH_SLOP: f32 = 8.0;
const THUMB_WIDTH: f32 = 8.0;
const RELEASE_TIMEOUT: Duration = Duration::from_millis(80);
const VELOCITY_SMOOTHING_SECS: f32 = 0.035;
const MIN_GLIDE_SPEED: f32 = 20.0;
const MAX_GLIDE_SPEED: f32 = 3600.0;
const GLIDE_DECAY_PER_SEC: f32 = 5.0;

pub(super) fn vertical<Message, R>(
    content: Element<'_, Message, Theme, R>,
) -> Scroll<'_, Message, R> {
    Scroll {
        content,
        id: None,
        remembered: None,
        size: Size::new(Length::Shrink, Length::Shrink),
    }
}

pub(super) struct Scroll<'a, Message, R = Renderer> {
    content: Element<'a, Message, Theme, R>,
    id: Option<Id>,
    remembered: Option<Rc<Cell<f32>>>,
    size: Size<Length>,
}

impl<Message, R> Scroll<'_, Message, R> {
    pub(super) fn id(mut self, id: scrollable::Id) -> Self {
        self.id = Some(id.into());
        self
    }

    pub(super) fn remember_offset(mut self, offset: Rc<Cell<f32>>) -> Self {
        self.remembered = Some(offset);
        self
    }

    pub(super) fn width(mut self, width: impl Into<Length>) -> Self {
        self.size.width = width.into();
        self
    }

    pub(super) fn height(mut self, height: impl Into<Length>) -> Self {
        self.size.height = height.into();
        self
    }
}

#[derive(Clone, Copy)]
enum Gesture {
    Pending {
        start: Point,
        pressed_at: Instant,
        sent_press: bool,
        horizontal: bool,
    },
    Scrolling(Drag),
    Control,
}

#[derive(Clone, Copy)]
struct Contact {
    id: touch::Finger,
    gesture: Gesture,
}

#[derive(Default)]
struct State {
    offset: Offset,
    interaction: Interaction,
}

#[derive(Default)]
enum Interaction {
    #[default]
    Idle,
    Touch(Contact),
    Glide(Glide),
}

impl Interaction {
    fn stop_glide(&mut self) -> bool {
        if matches!(self, Self::Glide(_)) {
            *self = Self::Idle;
            true
        } else {
            false
        }
    }
}

#[derive(Clone, Copy)]
struct Drag {
    position: f32,
    moved_at: Instant,
    speed: f32,
}

impl Drag {
    fn new(position: f32, moved_at: Instant) -> Self {
        Self {
            position,
            moved_at,
            speed: 0.0,
        }
    }

    fn move_to(&mut self, position: f32, now: Instant) -> f32 {
        let delta = self.position - position;
        if delta != 0.0 {
            let elapsed = now.saturating_duration_since(self.moved_at);
            let seconds = elapsed.as_secs_f32().max(1.0 / 120.0);
            let sample = (delta / seconds).clamp(-MAX_GLIDE_SPEED, MAX_GLIDE_SPEED);
            let weight = 1.0 - (-seconds / VELOCITY_SMOOTHING_SECS).exp();
            if self.speed.signum() != sample.signum() {
                self.speed = 0.0;
            }
            self.speed += (sample - self.speed) * weight;
            self.position = position;
            self.moved_at = now;
        }
        delta
    }

    fn release(self, now: Instant) -> Glide {
        let held = now.saturating_duration_since(self.moved_at);
        let speed = if held >= RELEASE_TIMEOUT {
            0.0
        } else {
            self.speed * (1.0 - held.as_secs_f32() / RELEASE_TIMEOUT.as_secs_f32())
        };
        Glide { speed, at: now }
    }
}

struct Glide {
    speed: f32,
    at: Instant,
}

impl Glide {
    fn can_continue(&self, offset: Offset, extent: f32) -> bool {
        let y = offset.pixels(extent);
        self.speed.abs() >= MIN_GLIDE_SPEED
            && if self.speed > 0.0 {
                y < extent
            } else {
                y > 0.0
            }
    }

    fn advance(&mut self, now: Instant, offset: &mut Offset, extent: f32) -> bool {
        let seconds = now.saturating_duration_since(self.at).as_secs_f32();
        let decay = (-GLIDE_DECAY_PER_SEC * seconds).exp();
        offset.shift(self.speed * (1.0 - decay) / GLIDE_DECAY_PER_SEC, extent);
        self.speed *= decay;
        self.at = now;
        self.can_continue(*offset, extent)
    }
}

#[derive(Clone, Copy)]
enum Offset {
    Absolute(f32),
    Relative(f32),
}

impl Default for Offset {
    fn default() -> Self {
        Self::Absolute(0.0)
    }
}

impl Offset {
    fn pixels(self, extent: f32) -> f32 {
        match self {
            Self::Absolute(y) => y.min(extent),
            Self::Relative(y) => y * extent,
        }
    }

    fn shift(&mut self, delta: f32, extent: f32) -> bool {
        let before = self.pixels(extent);
        let after = (before + delta).clamp(0.0, extent);
        if after == before {
            return false;
        }
        *self = Self::Absolute(after);
        true
    }
}

impl operation::Scrollable for State {
    fn snap_to(&mut self, offset: RelativeOffset) {
        self.interaction.stop_glide();
        self.offset = Offset::Relative(offset.y.clamp(0.0, 1.0));
    }

    fn scroll_to(&mut self, offset: AbsoluteOffset) {
        self.interaction.stop_glide();
        self.offset = Offset::Absolute(offset.y.max(0.0));
    }

    fn scroll_by(&mut self, offset: AbsoluteOffset, bounds: Rectangle, content: Rectangle) {
        self.interaction.stop_glide();
        self.offset
            .shift(offset.y, (content.height - bounds.height).max(0.0));
    }
}

struct Frame<'a> {
    bounds: Rectangle,
    visible: Rectangle,
    content: Layout<'a>,
    extent: f32,
    translation: Vector,
}

impl<'a> Frame<'a> {
    fn new(layout: Layout<'a>, viewport: Rectangle, offset: Offset) -> Self {
        let bounds = layout.bounds();
        let content = layout.children().next().unwrap();
        let extent = (content.bounds().height - bounds.height).max(0.0);
        Self {
            bounds,
            visible: bounds.intersection(&viewport).unwrap_or_default(),
            content,
            extent,
            translation: Vector::new(0.0, offset.pixels(extent)),
        }
    }

    fn child_viewport(&self) -> Rectangle {
        Rectangle {
            y: self.visible.y + self.translation.y,
            ..self.visible
        }
    }

    fn child_cursor(&self, cursor: mouse::Cursor) -> mouse::Cursor {
        cursor
            .position_over(self.visible)
            .map(|position| mouse::Cursor::Available(position + self.translation))
            .unwrap_or(mouse::Cursor::Unavailable)
    }

    fn thumb(&self) -> Option<Rectangle> {
        let bounds = self.bounds;
        if self.extent == 0.0 || bounds.height == 0.0 {
            return None;
        }
        let width = THUMB_WIDTH.min(bounds.width);
        let height = (bounds.height * bounds.height / self.content.bounds().height)
            .clamp(2.0_f32.min(bounds.height), bounds.height);
        let top = (bounds.height - height) * (self.translation.y / self.extent);
        Some(Rectangle::new(
            Point::new(bounds.x + bounds.width - width, bounds.y + top),
            Size::new(width, height),
        ))
    }
}

impl<Message, R: renderer::Renderer> Widget<Message, Theme, R> for Scroll<'_, Message, R> {
    fn size(&self) -> Size<Length> {
        self.size
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            offset: Offset::Absolute(self.remembered.as_ref().map_or(0.0, |offset| offset.get())),
            ..State::default()
        })
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(self.content.as_widget())]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.children[0].diff(self.content.as_widget());
    }

    fn layout(&self, tree: &mut Tree, renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::contained(limits, self.size.width, self.size.height, |limits| {
            let child_limits =
                layout::Limits::new(limits.min(), Size::new(limits.max().width, f32::MAX));
            self.content
                .as_widget()
                .layout(&mut tree.children[0], renderer, &child_limits)
        })
    }

    fn operate(&self, tree: &mut Tree, layout: Layout<'_>, renderer: &R, op: &mut dyn Operation) {
        let state = tree.state.downcast_mut::<State>();
        let frame = Frame::new(layout, layout.bounds(), state.offset);
        op.scrollable(
            state,
            self.id.as_ref(),
            frame.bounds,
            frame.content.bounds(),
            frame.translation,
        );
        op.container(self.id.as_ref(), frame.bounds, &mut |op| {
            self.content
                .as_widget()
                .operate(&mut tree.children[0], frame.content, renderer, op);
        });
    }

    fn on_event(
        &mut self,
        tree: &mut Tree,
        event: Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &R,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) -> event::Status {
        use event::Status::{Captured, Ignored};
        use touch::Event::{FingerLifted, FingerLost, FingerMoved, FingerPressed};

        let State {
            offset,
            interaction,
        } = tree.state.downcast_mut::<State>();
        let mut frame = Frame::new(layout, *viewport, *offset);
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                if let Interaction::Glide(glide) = interaction {
                    if glide.advance(now, offset, frame.extent) {
                        shell.request_redraw(window::RedrawRequest::NextFrame);
                    } else {
                        *interaction = Interaction::Idle;
                    }
                    frame.translation.y = offset.pixels(frame.extent);
                }
            }
            Event::Window(window::Event::Unfocused) => {
                interaction.stop_glide();
            }
            _ => {}
        }
        let child = &mut tree.children[0];
        let child_viewport = frame.child_viewport();
        let mut dispatch = |event, cursor| {
            self.content.as_widget_mut().on_event(
                child,
                event,
                frame.content,
                cursor,
                renderer,
                clipboard,
                shell,
                &child_viewport,
            )
        };

        if let Event::Touch(mut touch) = event {
            let (id, event_position) = match &mut touch {
                FingerPressed { id, position }
                | FingerMoved { id, position }
                | FingerLifted { id, position }
                | FingerLost { id, position } => (*id, position),
            };
            // Iced buttons use the cursor, but custom rails use the event position.
            let position = *event_position;
            let local = position + frame.translation;
            *event_position = local;
            let cursor = mouse::Cursor::Available(local);
            let event = Event::Touch(touch);

            let now = Instant::now();
            if matches!(touch, FingerPressed { .. }) {
                if matches!(interaction, Interaction::Touch(_)) || !frame.visible.contains(position)
                {
                    return Ignored;
                }
                let sent_press = !interaction.stop_glide();
                let status = if sent_press {
                    dispatch(event, cursor)
                } else {
                    Ignored
                };
                let grab = if status == Captured {
                    self.content.as_widget().mouse_interaction(
                        child,
                        frame.content,
                        cursor,
                        &child_viewport,
                        renderer,
                    )
                } else {
                    mouse::Interaction::None
                };
                let gesture = if grab == mouse::Interaction::Grabbing {
                    Gesture::Control
                } else {
                    Gesture::Pending {
                        start: position,
                        pressed_at: now,
                        sent_press,
                        horizontal: grab == mouse::Interaction::ResizingHorizontally,
                    }
                };
                *interaction = Interaction::Touch(Contact { id, gesture });
                return Captured;
            }

            let Interaction::Touch(active) = *interaction else {
                return Ignored;
            };
            if active.id != id {
                return Ignored;
            }
            if matches!(touch, FingerLost { .. }) {
                *interaction = Interaction::Idle;
                if matches!(
                    active.gesture,
                    Gesture::Control
                        | Gesture::Pending {
                            sent_press: true,
                            ..
                        }
                ) {
                    dispatch(event, cursor);
                }
                return Captured;
            }

            let lifted = matches!(touch, FingerLifted { .. });
            let clipped_cursor = frame.child_cursor(mouse::Cursor::Available(position));
            let previous = offset.pixels(frame.extent);
            let gesture = match active.gesture {
                Gesture::Control => {
                    dispatch(event, cursor);
                    Gesture::Control
                }
                Gesture::Pending {
                    start, sent_press, ..
                } if start.distance(position) < TOUCH_SLOP => {
                    if lifted && sent_press {
                        dispatch(event, clipped_cursor);
                    }
                    active.gesture
                }
                Gesture::Pending {
                    start,
                    horizontal: true,
                    ..
                } if (position.x - start.x).abs() > (position.y - start.y).abs() => {
                    dispatch(event, cursor);
                    Gesture::Control
                }
                Gesture::Pending {
                    start,
                    pressed_at,
                    sent_press,
                    ..
                } => {
                    if sent_press {
                        dispatch(
                            Event::Touch(FingerLost {
                                id,
                                position: local,
                            }),
                            clipped_cursor,
                        );
                    }
                    let mut drag = Drag::new(start.y, pressed_at);
                    offset.shift(drag.move_to(position.y, now), frame.extent);
                    if lifted {
                        active.gesture
                    } else {
                        Gesture::Scrolling(drag)
                    }
                }
                Gesture::Scrolling(mut drag) => {
                    offset.shift(drag.move_to(position.y, now), frame.extent);
                    Gesture::Scrolling(drag)
                }
            };
            if previous != offset.pixels(frame.extent) {
                shell.request_redraw(window::RedrawRequest::NextFrame);
            }
            *interaction = if lifted {
                match gesture {
                    Gesture::Scrolling(drag) => {
                        let glide = drag.release(now);
                        if glide.can_continue(*offset, frame.extent) {
                            shell.request_redraw(window::RedrawRequest::NextFrame);
                            Interaction::Glide(glide)
                        } else {
                            Interaction::Idle
                        }
                    }
                    _ => Interaction::Idle,
                }
            } else {
                Interaction::Touch(Contact { id, gesture })
            };
            return Captured;
        }

        let wheel = match event {
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => Some(match delta {
                mouse::ScrollDelta::Lines { y, .. } => -y * 60.0,
                mouse::ScrollDelta::Pixels { y, .. } => -y,
            }),
            _ => None,
        };
        let event = match event {
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                Event::Mouse(mouse::Event::CursorMoved {
                    position: position + frame.translation,
                })
            }
            event => event,
        };
        let status = dispatch(event, frame.child_cursor(cursor));
        if let Some(delta) = wheel.filter(|_| cursor.is_over(frame.visible)) {
            interaction.stop_glide();
            if status == Ignored && offset.shift(delta, frame.extent) {
                shell.request_redraw(window::RedrawRequest::NextFrame);
                return Captured;
            }
        }
        status
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut R,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let frame = Frame::new(layout, *viewport, state.offset);
        if frame.visible.width == 0.0 {
            return;
        }
        if let Some(offset) = &self.remembered {
            offset.set(frame.translation.y);
        }
        let cursor = if matches!(
            state.interaction,
            Interaction::Touch(Contact {
                gesture: Gesture::Scrolling(_),
                ..
            }) | Interaction::Glide(_)
        ) {
            mouse::Cursor::Unavailable
        } else {
            frame.child_cursor(cursor)
        };
        renderer.with_layer(frame.visible, |renderer| {
            renderer.with_translation(-frame.translation, |renderer| {
                // iced_tiny_skia 0.13 misses parts of translated text when computing damage.
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: frame.content.bounds(),
                        ..renderer::Quad::default()
                    },
                    iced::Color::TRANSPARENT,
                );
                self.content.as_widget().draw(
                    &tree.children[0],
                    renderer,
                    theme,
                    style,
                    frame.content,
                    cursor,
                    &frame.child_viewport(),
                );
            });
            if let Some(bounds) = frame.thumb() {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds,
                        border: border::rounded(THUMB_WIDTH / 2.0),
                        ..renderer::Quad::default()
                    },
                    OUTLINE,
                );
            }
        });
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &R,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        let frame = Frame::new(layout, *viewport, state.offset);
        let interaction = self.content.as_widget().mouse_interaction(
            &tree.children[0],
            frame.content,
            frame.child_cursor(cursor),
            &frame.child_viewport(),
            renderer,
        );
        // A scrollable layer still owns the wheel over gaps between controls.
        if cursor.is_over(frame.visible) && interaction == mouse::Interaction::None {
            mouse::Interaction::Idle
        } else {
            interaction
        }
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        layout: Layout<'_>,
        renderer: &R,
        translation: Vector,
    ) -> Option<overlay::Element<'a, Message, Theme, R>> {
        let state = tree.state.downcast_ref::<State>();
        let frame = Frame::new(layout, layout.bounds(), state.offset);
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            frame.content,
            renderer,
            translation - frame.translation,
        )
    }
}

impl<'a, Message: 'a, R: renderer::Renderer + 'a> From<Scroll<'a, Message, R>>
    for Element<'a, Message, Theme, R>
{
    fn from(scroll: Scroll<'a, Message, R>) -> Self {
        Self::new(scroll)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::advanced::clipboard;
    use iced::widget::{button, column, slider, Space};
    use iced::{Background, Fill, Transformation};
    use touch::Event::{FingerLifted, FingerLost, FingerMoved, FingerPressed};

    const VIEWPORT: Rectangle = Rectangle::new(Point::ORIGIN, Size::new(100.0, 100.0));
    const ID: touch::Finger = touch::Finger(1);

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum Action {
        Tap(u8),
        Slide(u16),
        Commit,
    }

    #[derive(Default)]
    struct DrawProbe(Option<Rectangle>);

    impl renderer::Renderer for DrawProbe {
        fn start_layer(&mut self, _: Rectangle) {}
        fn end_layer(&mut self) {}
        fn start_transformation(&mut self, _: Transformation) {}
        fn end_transformation(&mut self) {}

        fn fill_quad(&mut self, quad: renderer::Quad, background: impl Into<Background>) {
            if background.into() == Background::Color(OUTLINE) {
                self.0 = Some(quad.bounds);
            }
        }

        fn clear(&mut self) {
            self.0 = None;
        }
    }

    struct Fixture {
        widget: Element<'static, Action, Theme, DrawProbe>,
        tree: Tree,
        node: layout::Node,
        messages: Vec<Action>,
    }

    impl Fixture {
        fn new() -> Self {
            let row = |i| {
                button(Space::new(0, 0))
                    .width(Fill)
                    .height(50)
                    .padding(0)
                    .on_press(Action::Tap(i))
            };
            let slider = slider(0_u16..=100, 0, Action::Slide)
                .height(40)
                .on_release(Action::Commit);
            let widget: Element<'_, _, _, DrawProbe> =
                vertical(column![row(0), row(1), slider, row(2), row(3)].into())
                    .width(Fill)
                    .height(Fill)
                    .into();
            let mut tree = Tree::new(widget.as_widget());
            let node = widget.as_widget().layout(
                &mut tree,
                &DrawProbe::default(),
                &layout::Limits::new(Size::ZERO, VIEWPORT.size()),
            );
            Self {
                widget,
                tree,
                node,
                messages: Vec::new(),
            }
        }

        fn dispatch(&mut self, event: Event, cursor: mouse::Cursor) {
            self.widget.as_widget_mut().on_event(
                &mut self.tree,
                event,
                Layout::new(&self.node),
                cursor,
                &DrawProbe::default(),
                &mut clipboard::Null,
                &mut Shell::new(&mut self.messages),
                &VIEWPORT,
            );
        }

        fn touch(&mut self, event: touch::Event) {
            self.dispatch(Event::Touch(event), mouse::Cursor::Unavailable);
        }

        fn tap(&mut self, position: Point) {
            self.touch(FingerPressed { id: ID, position });
            self.touch(FingerLifted { id: ID, position });
        }

        fn redraw(&mut self, now: Instant) {
            self.dispatch(
                Event::Window(window::Event::RedrawRequested(now)),
                mouse::Cursor::Unavailable,
            );
        }

        fn thumb(&self) -> Rectangle {
            let mut renderer = DrawProbe::default();
            self.widget.as_widget().draw(
                &self.tree,
                &mut renderer,
                &Theme::Dark,
                &renderer::Style::default(),
                Layout::new(&self.node),
                mouse::Cursor::Unavailable,
                &VIEWPORT,
            );
            renderer.0.expect("overflow has a visual thumb")
        }
    }

    #[test]
    fn tap_survives_jitter_but_swipe_scrolls_without_activating_a_row() {
        let mut f = Fixture::new();
        let initial_thumb = f.thumb();
        let down = Point::new(30.0, 24.0);
        let jitter = Point::new(31.0, 25.0);
        f.touch(FingerPressed {
            id: ID,
            position: down,
        });
        f.touch(FingerMoved {
            id: ID,
            position: jitter,
        });
        assert!(f.messages.is_empty());
        assert_eq!(f.thumb(), initial_thumb);
        f.touch(FingerLifted {
            id: ID,
            position: jitter,
        });
        assert_eq!(std::mem::take(&mut f.messages), [Action::Tap(0)]);

        let up = Point::new(30.0, 14.0);
        f.touch(FingerPressed {
            id: ID,
            position: Point::new(30.0, 74.0),
        });
        f.touch(FingerMoved {
            id: ID,
            position: up,
        });
        assert!(f.thumb().y > initial_thumb.y);
        f.touch(FingerLifted {
            id: ID,
            position: up,
        });
        assert!(f.messages.is_empty());
        f.tap(up);
        assert!(f.messages.is_empty(), "a tap on moving content stops it");
        f.tap(up);
        assert_eq!(f.messages, [Action::Tap(1)]);
    }

    #[test]
    fn flick_keeps_scrolling_after_lift_and_slows_each_frame() {
        let mut f = Fixture::new();
        let position = Point::new(30.0, 64.0);
        f.touch(FingerPressed {
            id: ID,
            position: Point::new(30.0, 84.0),
        });
        f.touch(FingerMoved { id: ID, position });
        f.touch(FingerLifted { id: ID, position });
        let released = f.thumb().y;
        let now = Instant::now();
        f.redraw(now + Duration::from_millis(32));
        let first = f.thumb().y;
        f.redraw(now + Duration::from_millis(64));
        let second = f.thumb().y;
        assert!(first > released && second > first);
        assert!(second - first < first - released);

        f.redraw(now + Duration::from_secs(2));
        let stopped = f.thumb();
        f.redraw(now + Duration::from_secs(3));
        assert_eq!(f.thumb(), stopped);
        assert!(stopped.y + stopped.height <= VIEWPORT.height);
        assert!(f.messages.is_empty());
    }

    #[test]
    fn pausing_before_release_discards_the_swipe_speed() {
        let now = Instant::now();
        let mut drag = Drag::new(80.0, now);
        let moved = now + Duration::from_millis(20);
        let offset = Offset::Absolute(drag.move_to(40.0, moved));
        assert!(drag.release(moved).can_continue(offset, 100.0));
        assert!(!drag
            .release(moved + Duration::from_millis(100))
            .can_continue(offset, 100.0));
    }

    #[test]
    fn scrolled_slider_gets_the_first_move_and_keeps_ownership_outside_viewport() {
        let mut f = Fixture::new();
        let up = Point::new(30.0, 25.0);
        f.touch(FingerPressed {
            id: ID,
            position: Point::new(30.0, 85.0),
        });
        f.touch(FingerMoved {
            id: ID,
            position: up,
        });
        f.touch(FingerLost {
            id: ID,
            position: up,
        });
        let before = f.thumb();

        f.touch(FingerPressed {
            id: ID,
            position: Point::new(25.0, 60.0),
        });
        f.touch(FingerMoved {
            id: ID,
            position: Point::new(28.0, 59.0),
        });
        assert_eq!(f.messages, [Action::Slide(25), Action::Slide(28)]);
        let outside = Point::new(125.0, 150.0);
        f.touch(FingerMoved {
            id: ID,
            position: outside,
        });
        f.touch(FingerLifted {
            id: ID,
            position: outside,
        });
        assert_eq!(
            f.messages,
            [
                Action::Slide(25),
                Action::Slide(28),
                Action::Slide(100),
                Action::Commit
            ]
        );
        assert_eq!(f.thumb(), before);
    }

    #[test]
    fn painted_thumb_and_its_track_do_not_intercept_taps_or_drags() {
        let mut f = Fixture::new();
        let thumb = f.thumb();
        let point = thumb.center();
        f.tap(point);
        let cursor = mouse::Cursor::Available(Point::new(point.x, 85.0));
        f.dispatch(
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            cursor,
        );
        f.dispatch(
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            cursor,
        );
        assert_eq!(
            std::mem::take(&mut f.messages),
            [Action::Tap(0), Action::Tap(1)]
        );
        assert_eq!(f.thumb(), thumb);

        let up = Point::new(point.x, 0.0);
        f.touch(FingerPressed {
            id: ID,
            position: point,
        });
        f.touch(FingerMoved {
            id: ID,
            position: up,
        });
        f.touch(FingerLifted {
            id: ID,
            position: up,
        });
        assert!(f.thumb().y > thumb.y);
        assert!(f.messages.is_empty());
    }
}
