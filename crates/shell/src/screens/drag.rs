use super::{ui, Action, Message, ACCENT, INK, OUTLINE};
use iced::advanced::widget::{tree, Tree};
use iced::advanced::{layout, mouse, renderer, Clipboard, Layout, Shell, Widget};
use iced::gradient::Linear;
use iced::keyboard::{self, key::Named, Key};
use iced::{
    border, event, touch, Background, Color, Element, Event, Length, Point, Rectangle, Renderer,
    Size, Theme,
};

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum Contact {
    Mouse,
    Touch(touch::Finger),
}

#[derive(Default)]
struct Gesture {
    active: Option<(Contact, usize)>,
    last_rail_value: Option<u16>,
}

pub(super) struct Rail {
    pub value: u16,
    pub low: u16,
    pub high: u16,
    pub track: Background,
    pub change: fn(u16) -> Action,
    pub release: Option<Action>,
    pub cancel: Option<Action>,
    pub enabled: bool,
}

pub(super) struct Graph<'a> {
    pub points: &'a [(i16, u8)],
    pub selected: usize,
    pub locked: bool,
    pub keyboard_edit: bool,
}

enum Drag<'a> {
    Rail(Box<Rail>),
    Graph(Graph<'a>),
}

impl<'a> From<Graph<'a>> for Element<'a, Message> {
    fn from(graph: Graph<'a>) -> Self {
        Self::new(Drag::Graph(graph))
    }
}

impl<'a> From<Rail> for Element<'a, Message> {
    fn from(rail: Rail) -> Self {
        Self::new(Drag::Rail(Box::new(rail)))
    }
}

fn quad(
    renderer: &mut Renderer,
    bounds: Rectangle,
    background: impl Into<Background>,
    radius: f32,
) {
    renderer::Renderer::fill_quad(
        renderer,
        renderer::Quad {
            bounds,
            border: border::rounded(radius),
            ..renderer::Quad::default()
        },
        background,
    );
}

fn disc(renderer: &mut Renderer, center: Point, radius: f32, color: Color) {
    quad(
        renderer,
        Rectangle::new(
            Point::new(center.x - radius, center.y - radius),
            Size::new(2.0 * radius, 2.0 * radius),
        ),
        color,
        radius,
    );
}

fn area(bounds: Rectangle) -> Rectangle {
    Rectangle::new(
        Point::new(bounds.x + 20.0, bounds.y + 16.0),
        Size::new(
            (bounds.width - 40.0).max(1.0),
            (bounds.height - 32.0).max(1.0),
        ),
    )
}

fn rail_area(bounds: Rectangle) -> Rectangle {
    Rectangle::new(
        Point::new(bounds.x + 19.0, bounds.center_y() - 12.0),
        Size::new((bounds.width - 38.0).max(1.0), 24.0),
    )
}

fn position(range: Rectangle, (temp, pwm): (i16, u8)) -> Point {
    Point::new(
        range.x + range.width * (f32::from(temp) / 120.0).clamp(0.0, 1.0),
        range.y + range.height * (1.0 - f32::from(pwm) / 255.0),
    )
}

impl Drag<'_> {
    fn begin(&self, point: Point, bounds: Rectangle) -> Option<usize> {
        if !bounds.contains(point) {
            return None;
        }
        match self {
            Self::Rail(rail) if rail.enabled => Some(0),
            Self::Graph(graph) if !graph.locked => graph
                .points
                .iter()
                .copied()
                .enumerate()
                .filter(|(_, (temp, _))| (0..=120).contains(temp))
                .map(|(index, value)| (index, position(area(bounds), value).distance(point)))
                .filter(|(_, distance)| *distance <= 38.0)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(index, _)| index),
            _ => None,
        }
    }

    fn change(&self, point: Point, bounds: Rectangle, gesture: &mut Gesture) -> Option<Action> {
        let (_, index) = gesture.active?;
        match self {
            Self::Rail(rail) => {
                let track = rail_area(bounds);
                let fraction = ((point.x - track.x) / track.width).clamp(0.0, 1.0);
                let value = rail.low + (fraction * f32::from(rail.high - rail.low)).round() as u16;
                (gesture.last_rail_value.replace(value) != Some(value))
                    .then(|| (rail.change)(value))
            }
            Self::Graph(_) => {
                let plot = area(bounds);
                let temp =
                    (((point.x - plot.x) / plot.width).clamp(0.0, 1.0) * 120.0).round() as i16;
                let pwm = ((1.0 - ((point.y - plot.y) / plot.height).clamp(0.0, 1.0)) * 255.0)
                    .round() as u8;
                Some(Action::FanMove(index, temp, pwm))
            }
        }
    }

    fn release(&self, inside: bool) -> Option<Action> {
        match self {
            Self::Rail(rail) if inside => rail.release.clone(),
            Self::Rail(rail) => rail.cancel.clone(),
            Self::Graph(_) => None,
        }
    }
}

impl Widget<Message, Theme, Renderer> for Drag<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(
            Length::Fill,
            match self {
                Self::Rail(_) => 60.into(),
                Self::Graph(_) => Length::Fill,
            },
        )
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Gesture>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Gesture::default())
    }

    fn layout(&self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        let size = self.size();
        layout::Node::new(limits.resolve(size.width, size.height, Size::ZERO))
    }

    fn draw(
        &self,
        _: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        match self {
            Self::Rail(rail) => {
                let bounds = rail_area(layout.bounds());
                quad(
                    renderer,
                    bounds,
                    if rail.enabled {
                        rail.track
                    } else {
                        OUTLINE.into()
                    },
                    12.0,
                );
                let fraction = f32::from(rail.value.saturating_sub(rail.low))
                    / f32::from((rail.high - rail.low).max(1));
                let point = Point::new(
                    bounds.x + bounds.width * fraction.clamp(0.0, 1.0),
                    bounds.center_y(),
                );
                disc(renderer, point, 21.0, INK);
                disc(renderer, point, 16.0, ui::BACK);
            }
            Self::Graph(graph) => draw_graph(graph, renderer, area(layout.bounds())),
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        let active = tree.state.downcast_ref::<Gesture>().active;
        if matches!(
            (self, active),
            (Self::Rail(_), Some((Contact::Touch(_), _)))
        ) {
            mouse::Interaction::ResizingHorizontally
        } else if active.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor
            .position()
            .and_then(|point| self.begin(point, layout.bounds()))
            .is_some()
        {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }

    fn on_event(
        &mut self,
        tree: &mut Tree,
        event: Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) -> event::Status {
        let gesture = tree.state.downcast_mut::<Gesture>();
        let bounds = layout.bounds();
        let mut publish = |action| shell.publish(ui::msg(action));
        match event {
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(key),
                ..
            }) => {
                let Self::Graph(graph) = self else {
                    return event::Status::Ignored;
                };
                let Some(&(temp, pwm)) = graph
                    .points
                    .get(graph.selected)
                    .filter(|_| !graph.locked && gesture.active.is_none())
                else {
                    return event::Status::Ignored;
                };
                let index = graph.selected;
                let action = match key {
                    Named::Enter | Named::Space => Action::FanKeyboard(!graph.keyboard_edit),
                    Named::Escape if graph.keyboard_edit => Action::FanKeyboard(false),
                    Named::PageUp => Action::FanSelectPoint(index.saturating_sub(1)),
                    Named::PageDown => {
                        Action::FanSelectPoint((index + 1).min(graph.points.len() - 1))
                    }
                    Named::ArrowLeft if graph.keyboard_edit => {
                        Action::FanMove(index, temp - 1, pwm)
                    }
                    Named::ArrowRight if graph.keyboard_edit => {
                        Action::FanMove(index, temp + 1, pwm)
                    }
                    Named::ArrowDown if graph.keyboard_edit => {
                        Action::FanMove(index, temp, pwm.saturating_sub(1))
                    }
                    Named::ArrowUp if graph.keyboard_edit => {
                        Action::FanMove(index, temp, pwm.saturating_add(1))
                    }
                    Named::ArrowLeft => Action::FanSelectPoint(index.saturating_sub(1)),
                    Named::ArrowRight => {
                        Action::FanSelectPoint((index + 1).min(graph.points.len() - 1))
                    }
                    _ => return event::Status::Ignored,
                };
                publish(action);
            }
            event => {
                enum Input {
                    Press(Point),
                    Move(Point),
                    Release(Option<Point>),
                }
                let (contact, input) = match event {
                    Event::Touch(touch::Event::FingerPressed { id, position }) => {
                        (Contact::Touch(id), Input::Press(position))
                    }
                    Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                        let Some(position) = cursor.position() else {
                            return event::Status::Ignored;
                        };
                        (Contact::Mouse, Input::Press(position))
                    }
                    Event::Touch(touch::Event::FingerMoved { id, position }) => {
                        (Contact::Touch(id), Input::Move(position))
                    }
                    Event::Mouse(mouse::Event::CursorMoved { position }) => {
                        (Contact::Mouse, Input::Move(position))
                    }
                    Event::Touch(touch::Event::FingerLifted { id, position }) => {
                        (Contact::Touch(id), Input::Release(Some(position)))
                    }
                    Event::Touch(touch::Event::FingerLost { id, .. }) => {
                        (Contact::Touch(id), Input::Release(None))
                    }
                    Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                        (Contact::Mouse, Input::Release(cursor.position()))
                    }
                    _ => return event::Status::Ignored,
                };
                let owns = gesture.active.is_some_and(|(active, _)| active == contact);
                match input {
                    Input::Press(position)
                        if gesture.active.is_none() && viewport.contains(position) =>
                    {
                        let Some(index) = self.begin(position, bounds) else {
                            return event::Status::Ignored;
                        };
                        gesture.active = Some((contact, index));
                        gesture.last_rail_value = None;
                        if let Some(action) = match self {
                            Self::Graph(_) => Some(Action::FanSelectPoint(index)),
                            Self::Rail(_) if matches!(contact, Contact::Touch(_)) => None,
                            Self::Rail(_) => self.change(position, bounds, gesture),
                        } {
                            publish(action);
                        }
                    }
                    Input::Move(position) if owns => self
                        .change(position, bounds, gesture)
                        .into_iter()
                        .for_each(&mut publish),
                    Input::Release(position) if owns => {
                        let inside = position
                            .filter(|point| bounds.contains(*point) && viewport.contains(*point));
                        if let (Self::Rail(_), Some(point)) = (&*self, inside) {
                            if let Some(action) = self.change(point, bounds, gesture) {
                                publish(action);
                            }
                        }
                        gesture.active = None;
                        if let Some(action) = self.release(inside.is_some()) {
                            publish(action);
                        }
                    }
                    _ => return event::Status::Ignored,
                }
            }
        }
        event::Status::Captured
    }
}

fn draw_graph(graph: &Graph<'_>, renderer: &mut Renderer, plot: Rectangle) {
    use iced::advanced::graphics::geometry::Renderer as _;
    use iced::advanced::Renderer as _;
    use iced::widget::canvas::{Frame, Path, Stroke};
    for i in 0..=4 {
        quad(
            renderer,
            Rectangle::new(
                Point::new(plot.x, plot.y + plot.height * i as f32 / 4.0),
                Size::new(plot.width, 1.5),
            ),
            OUTLINE,
            0.0,
        );
    }
    let local = Rectangle::new(Point::new(4.0, 4.0), plot.size());
    let width = (plot.width + 8.0).ceil();
    let height = (plot.height + 8.0).ceil();
    if let Some((first, last)) = graph.points.first().zip(graph.points.last()) {
        let path = Path::new(|path| {
            path.move_to(position(local, (0, first.1)));
            for &point in graph.points {
                path.line_to(position(local, point));
            }
            path.line_to(position(local, (120, last.1)));
        });
        let mut frame = Frame::new(renderer, Size::new(width, height));
        frame.stroke(&path, Stroke::default().with_width(4.0).with_color(INK));
        renderer.with_translation(iced::Vector::new(plot.x - 4.0, plot.y - 4.0), |renderer| {
            renderer.draw_geometry(frame.into_geometry());
        });
    }
    for (index, point) in graph.points.iter().copied().enumerate() {
        let point = position(plot, point);
        if index == graph.selected {
            disc(renderer, point, 27.0, INK);
            disc(renderer, point, 25.0, ui::FIELD);
        }
        disc(renderer, point, 11.0, INK);
        disc(renderer, point, 6.0, ui::BACK);
    }
}

pub(super) fn gradient(colors: &[Color]) -> Background {
    let mut track = Linear::new(std::f32::consts::FRAC_PI_2);
    for (index, color) in colors.iter().copied().enumerate() {
        track = track.add_stop(index as f32 / (colors.len() - 1) as f32, color);
    }
    Background::Gradient(track.into())
}

pub(super) fn solid_gradient() -> Background {
    gradient(&[ui::FIELD, ACCENT])
}

#[test]
fn slider_previews_horizontal_drags_and_leaves_vertical_drags_to_the_list() {
    use iced::touch::Event::{FingerLifted, FingerMoved, FingerPressed};
    use iced::widget::{column, Space};

    let renderer = Renderer::Secondary(iced_tiny_skia::Renderer::new(
        iced::Font::DEFAULT,
        iced::Pixels(16.0),
    ));
    let view = Rectangle::new(Point::ORIGIN, Size::new(200.0, 100.0));
    let swipe = |positions: &[Point], lift: bool| {
        let slider = Rail {
            value: 0,
            low: 0,
            high: 100,
            track: solid_gradient(),
            change: Action::PercentEdit,
            release: Some(Action::PercentCommit),
            cancel: None,
            enabled: true,
        };
        let mut list = crate::scroll::vertical(column![slider, Space::with_height(200)].into());
        let mut tree = Tree::new(&list as &dyn Widget<Message, Theme, Renderer>);
        let layout = list.layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, view.size()),
        );
        let mut messages = Vec::new();
        let id = touch::Finger(1);
        let press = FingerPressed {
            id,
            position: Point::new(100.0, 30.0),
        };
        let moves = positions
            .iter()
            .map(|&position| FingerMoved { id, position });
        let release = lift.then(|| FingerLifted {
            id,
            position: *positions.last().unwrap(),
        });
        for event in std::iter::once(press).chain(moves).chain(release) {
            list.on_event(
                &mut tree,
                Event::Touch(event),
                Layout::new(&layout),
                mouse::Cursor::Unavailable,
                &renderer,
                &mut iced::advanced::clipboard::Null,
                &mut Shell::new(&mut messages),
                &view,
            );
        }
        messages
    };
    assert!(swipe(&[Point::new(102.0, 5.0)], true).is_empty());
    assert!(matches!(
        swipe(&[Point::new(130.0, 30.0), Point::new(165.0, 30.0)], false).as_slice(),
        [Message::Control(Action::PercentEdit(first)), Message::Control(Action::PercentEdit(second))] if first < second
    ));
    for end in [Point::new(100.0, 30.0), Point::new(165.0, 32.0)] {
        assert!(matches!(
            swipe(&[end], true).as_slice(),
            [
                Message::Control(Action::PercentEdit(_)),
                Message::Control(Action::PercentCommit)
            ]
        ));
    }
}
