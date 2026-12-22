use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{layout, mouse, renderer, Clipboard, Layout, Shell, Widget};
use iced::{
    event, touch, window, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector,
};
use std::cell::Cell;

pub(crate) fn single_contact<'a, Message: 'a>(
    controls: Element<'a, Message>,
    simulate_touch: bool,
    software_renderer: &'a Cell<bool>,
) -> Element<'a, Message> {
    Element::new(SingleContact {
        controls,
        simulate_touch,
        software_renderer,
    })
}

struct SingleContact<'a, Message> {
    controls: Element<'a, Message>,
    simulate_touch: bool,
    software_renderer: &'a Cell<bool>,
}

const MOUSE_FINGER: touch::Finger = touch::Finger(u64::MAX);

fn mouse_as_touch(event: Event, cursor: mouse::Cursor, contact: Option<Contact>) -> Event {
    use mouse::{Button::Left, Event::*};
    use touch::Event::{FingerLifted, FingerLost, FingerMoved, FingerPressed};

    let id = MOUSE_FINGER;
    let touch = match (&event, contact) {
        (Event::Mouse(ButtonPressed(Left)), None) => cursor
            .position()
            .map(|position| FingerPressed { id, position }),
        (Event::Mouse(CursorMoved { position }), Some(active)) if active.id == id => {
            Some(FingerMoved {
                id,
                position: *position,
            })
        }
        (Event::Mouse(ButtonReleased(Left)), Some(active)) if active.id == id => {
            Some(match cursor.position() {
                Some(position) => FingerLifted { id, position },
                None => FingerLost {
                    id,
                    position: active.position,
                },
            })
        }
        (Event::Mouse(CursorLeft), Some(active)) if active.id == id => Some(FingerLost {
            id,
            position: active.position,
        }),
        _ => None,
    };
    touch.map_or(event, Event::Touch)
}

#[derive(Clone, Copy)]
struct Contact {
    id: touch::Finger,
    position: Point,
}

impl<Message> Widget<Message, Theme, Renderer> for SingleContact<'_, Message> {
    fn size(&self) -> Size<Length> {
        self.controls.as_widget().size()
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Option<Contact>>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(None::<Contact>)
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(self.controls.as_widget())]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.children[0].diff(self.controls.as_widget());
    }

    fn layout(
        &self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.software_renderer
            .set(matches!(renderer, Renderer::Secondary(_)));
        self.controls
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
        self.controls.as_widget().draw(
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
        self.controls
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
        self.controls.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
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
    ) -> Option<iced::advanced::overlay::Element<'a, Message, Theme, Renderer>> {
        self.controls
            .as_widget_mut()
            .overlay(&mut tree.children[0], layout, renderer, translation)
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
        let contact = tree.state.downcast_mut::<Option<Contact>>();
        let event = if self.simulate_touch {
            mouse_as_touch(event, cursor, *contact)
        } else {
            event
        };
        let mut dispatch = |event, cursor| {
            self.controls.as_widget_mut().on_event(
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
        // winit supplies one cursor for the batch, not one per touch event.
        let cursor = match event {
            Event::Touch(touch::Event::FingerPressed { id, position }) if contact.is_none() => {
                *contact = Some(Contact { id, position });
                mouse::Cursor::Available(position)
            }
            Event::Touch(
                touch::Event::FingerLifted { id, position }
                | touch::Event::FingerLost { id, position },
            ) if contact.is_some_and(|active| active.id == id) => {
                *contact = None;
                mouse::Cursor::Available(position)
            }
            Event::Touch(touch::Event::FingerMoved { id, position })
                if contact.is_some_and(|active| active.id == id) =>
            {
                *contact = Some(Contact { id, position });
                mouse::Cursor::Available(position)
            }
            Event::Touch(_) => return event::Status::Ignored,
            Event::Mouse(_) if contact.is_some() => return event::Status::Ignored,
            Event::Window(window::Event::Unfocused) => {
                if let Some(Contact { id, position }) = contact.take() {
                    dispatch(
                        Event::Touch(touch::Event::FingerLost { id, position }),
                        mouse::Cursor::Available(position),
                    );
                }
                cursor
            }
            _ => cursor,
        };
        dispatch(event, cursor)
    }
}
