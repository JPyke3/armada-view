use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Shell, Widget};
use iced::{event, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Motion {
    pub sheet: Tween,
    pub page: Tween,
    pub tab: Tween,
}

impl Motion {
    pub fn finish(&mut self) {
        self.sheet.span = None;
        self.page.span = None;
        self.tab.span = None;
    }

    pub fn active(&self, now: Instant) -> bool {
        [&self.sheet, &self.page, &self.tab]
            .iter()
            .any(|tween| tween.running(now))
    }
}

pub struct AmbientFrame {
    pub tag_opacity: f32,
    pub travel: f32,
    pub grayscale: f32,
    pub dim: f32,
}

impl AmbientFrame {
    pub const DURATION: Duration = Duration::from_millis(1480);

    pub fn at(start: Instant, now: Instant) -> Self {
        let elapsed = now.saturating_duration_since(start).as_secs_f32();
        let ease = |start: f32, end: f32| {
            let t = ((elapsed - start) / (end - start)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        Self {
            tag_opacity: 1.0 - ease(0.0, 0.15),
            travel: ease(0.0, 0.62),
            grayscale: ease(0.58, 0.9),
            dim: ease(0.9, Self::DURATION.as_secs_f32()),
        }
    }
}

#[derive(Default)]
pub struct Tween {
    from: f32,
    to: f32,
    span: Option<(Instant, Duration)>,
}

impl Tween {
    pub fn start(&mut self, from: f32, to: f32, now: Instant, millis: u64) {
        *self = Self {
            from,
            to,
            span: Some((now, Duration::from_millis(millis))),
        };
    }

    pub fn value(&self, now: Instant, animate: bool) -> f32 {
        if !animate {
            return self.to;
        }
        if let Some((start, duration)) = self.span {
            let progress =
                now.saturating_duration_since(start).as_secs_f32() / duration.as_secs_f32();
            if progress < 1.0 {
                return self.to + (self.from - self.to) * (1.0 - progress).powi(3);
            }
        }
        self.to
    }

    fn running(&self, now: Instant) -> bool {
        self.span
            .is_some_and(|(start, duration)| now.saturating_duration_since(start) < duration)
    }
}

pub fn slide<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    offset: Vector,
) -> Element<'a, Message> {
    Element::new(Slide {
        content: content.into(),
        offset,
    })
}

struct Slide<'a, Message> {
    content: Element<'a, Message>,
    offset: Vector,
}

impl<Message> Widget<Message, Theme, Renderer> for Slide<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Slide<'static, ()>>()
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(self.content.as_widget())]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.children[0].diff(self.content.as_widget());
    }

    fn layout(
        &self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let content = self
            .content
            .as_widget()
            .layout(&mut tree.children[0], renderer, limits);
        layout::Node::with_children(content.size(), vec![content.translate(self.offset)])
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let draw = |renderer: &mut Renderer, viewport: &Rectangle| {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                child(layout),
                cursor,
                viewport,
            );
        };
        if self.offset == Vector::ZERO {
            draw(renderer, viewport);
        } else if let Some(clip) = layout.bounds().intersection(viewport) {
            use iced::advanced::Renderer as _;
            renderer.with_layer(clip, |renderer| draw(renderer, &clip));
        }
    }

    fn operate(
        &self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget()
            .operate(&mut tree.children[0], child(layout), renderer, operation);
    }

    fn on_event(
        &mut self,
        tree: &mut Tree,
        event: Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) -> event::Status {
        let cursor = self.clip_cursor(layout, cursor);
        self.content.as_widget_mut().on_event(
            &mut tree.children[0],
            event,
            child(layout),
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        )
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            child(layout),
            self.clip_cursor(layout, cursor),
            viewport,
            renderer,
        )
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        translation: Vector,
    ) -> Option<overlay::Element<'a, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            child(layout),
            renderer,
            translation,
        )
    }
}

impl<Message> Slide<'_, Message> {
    fn clip_cursor(&self, layout: Layout<'_>, cursor: mouse::Cursor) -> mouse::Cursor {
        if self.offset == Vector::ZERO || cursor.is_over(layout.bounds()) {
            cursor
        } else {
            mouse::Cursor::Unavailable
        }
    }
}

fn child(layout: Layout<'_>) -> Layout<'_> {
    layout.children().next().unwrap()
}

#[test]
fn software_navigation_uses_the_target_position_immediately() {
    let start = Instant::now();
    let mut tab = Tween::default();
    tab.start(0.0, 2.0, start, 290);
    assert_eq!(tab.value(start, true), 0.0);
    assert_eq!(tab.value(start, false), 2.0);
}

#[test]
fn opening_and_reopening_a_slide_rebuilds_the_placeholder() {
    let placeholder: Element<'_, ()> = iced::widget::Space::new(1, 1).into();
    let sheet: Element<'_, ()> = slide(iced::widget::Space::new(1, 1), Vector::ZERO);
    let mut tree = Tree::new(placeholder.as_widget());
    for _ in 0..2 {
        tree.diff(sheet.as_widget());
        assert_eq!(tree.children.len(), 1);
        tree.diff(placeholder.as_widget());
        assert!(tree.children.is_empty());
    }
}
