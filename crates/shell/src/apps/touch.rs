use crate::Message;
use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{layout, mouse, renderer, Clipboard, Layout, Shell, Widget};
use iced::{event, touch, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme};

pub(super) fn scrollable_buttons(content: Element<'_, Message>) -> Element<'_, Message> {
    Element::new(Input {
        content,
        modal: false,
    })
}

pub(super) fn modal(content: Element<'_, Message>) -> Element<'_, Message> {
    Element::new(Input {
        content,
        modal: true,
    })
}

struct Input<'a> {
    content: Element<'a, Message>,
    modal: bool,
}

impl Widget<Message, Theme, Renderer> for Input<'_> {
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Option<Point>>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(None::<Point>)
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
        self.content
            .as_widget()
            .layout(&mut tree.children[0], renderer, limits)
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
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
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
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let interaction = self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        );
        if self.modal && interaction == mouse::Interaction::None && cursor.is_over(layout.bounds())
        {
            mouse::Interaction::Idle
        } else {
            interaction
        }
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
        let contact = tree.state.downcast_mut::<Option<Point>>();
        let mut dispatch = |event| {
            self.content.as_widget_mut().on_event(
                &mut tree.children[0],
                event,
                layout,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            )
        };
        if self.modal {
            let within = matches!(event, Event::Mouse(_) | Event::Touch(_))
                && cursor.is_over(layout.bounds());
            let status = dispatch(event);
            return if within {
                event::Status::Captured
            } else {
                status
            };
        }
        match event {
            Event::Touch(touch::Event::FingerPressed { position, .. }) => {
                *contact = cursor.position_over(*viewport).map(|_| position);
                dispatch(event);
                // Capture in the button would prevent iced's scrollable from starting a touch drag.
                event::Status::Ignored
            }
            Event::Touch(touch::Event::FingerMoved { id, position }) => {
                if let Some(start) = *contact {
                    if start.distance(position) < 8.0 {
                        return event::Status::Captured;
                    }
                    *contact = None;
                    dispatch(Event::Touch(touch::Event::FingerLost { id, position }));
                }
                event::Status::Ignored
            }
            Event::Touch(touch::Event::FingerLifted { .. }) => {
                if contact.take().is_some() {
                    dispatch(event)
                } else {
                    event::Status::Ignored
                }
            }
            Event::Touch(touch::Event::FingerLost { .. }) => {
                *contact = None;
                dispatch(event)
            }
            event => dispatch(event),
        }
    }
}
