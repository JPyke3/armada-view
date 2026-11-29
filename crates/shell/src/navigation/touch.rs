use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{layout, mouse, renderer, Clipboard, Layout, Shell, Widget};
use iced::{event, touch, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};

pub(super) fn single_contact<'a, Message: 'a>(
    controls: Element<'a, Message>,
) -> Element<'a, Message> {
    Element::new(SingleContact(controls))
}

struct SingleContact<'a, Message>(Element<'a, Message>);

impl<Message> Widget<Message, Theme, Renderer> for SingleContact<'_, Message> {
    fn size(&self) -> Size<Length> {
        self.0.as_widget().size()
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Option<touch::Finger>>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(None::<touch::Finger>)
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(self.0.as_widget())]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.children[0].diff(self.0.as_widget());
    }

    fn layout(
        &self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.0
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
        self.0.as_widget().draw(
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
        self.0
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
        self.0
            .as_widget()
            .mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        translation: Vector,
    ) -> Option<iced::advanced::overlay::Element<'a, Message, Theme, Renderer>> {
        self.0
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
        let contact = tree.state.downcast_mut::<Option<touch::Finger>>();
        let cursor = match event {
            Event::Touch(touch::Event::FingerPressed { id, position }) if contact.is_none() => {
                *contact = Some(id);
                mouse::Cursor::Available(position)
            }
            Event::Touch(
                touch::Event::FingerLifted { id, position }
                | touch::Event::FingerLost { id, position },
            ) if *contact == Some(id) => {
                *contact = None;
                mouse::Cursor::Available(position)
            }
            Event::Touch(touch::Event::FingerMoved { id, position }) if *contact == Some(id) => {
                mouse::Cursor::Available(position)
            }
            Event::Touch(_) => return event::Status::Ignored,
            Event::Mouse(_) if contact.is_some() => return event::Status::Ignored,
            _ => cursor,
        };
        self.0.as_widget_mut().on_event(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        )
    }
}
