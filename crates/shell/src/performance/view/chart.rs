use super::super::telemetry::Pacing;
use crate::Message;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use iced::{color, mouse, Color, Element, Fill, Point, Rectangle, Renderer, Size, Theme};
use std::time::Duration;

const BLUE: Color = color!(0x1a75e8);
const GAP: Duration = Duration::from_millis(600);

pub(super) fn chart(pacing: &Pacing, scale: f32) -> Element<'_, Message> {
    Canvas::new(FrameChart { pacing, scale })
        .width(Fill)
        .height(8.0 * scale)
        .into()
}

struct FrameChart<'a> {
    pacing: &'a Pacing,
    scale: f32,
}

impl canvas::Program<Message> for FrameChart<'_> {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        // iced_tiny_skia 0.13 clips translated canvas paths in window coordinates.
        let mut frame = Frame::new(
            renderer,
            Size::new(
                bounds.width + bounds.x.max(0.0),
                bounds.height + bounds.y.max(0.0),
            ),
        );
        let scale = self.scale;
        let end = bounds.width;
        let samples = &self.pacing.history;
        let peak = samples.iter().filter_map(|s| s.ms).fold(1.0, f32::max);
        let Some((first, last)) = samples.first().zip(samples.last()) else {
            return Vec::new();
        };
        let seconds = last
            .at
            .saturating_duration_since(first.at)
            .as_secs_f32()
            .max(0.001);
        let y = |ms: f32| bounds.height - scale * 0.5 - (bounds.height - scale) * ms / peak;
        let mut run = Vec::new();
        let mut previous = None;
        for sample in &self.pacing.history {
            let gap = previous.is_some_and(|at| sample.at.saturating_duration_since(at) > GAP);
            if gap || sample.ms.is_none() {
                trace(&mut frame, &run, scale);
                run.clear();
            }
            previous = Some(sample.at);
            if let Some(ms) = sample.ms {
                let ratio = sample.at.saturating_duration_since(first.at).as_secs_f32() / seconds;
                run.push(Point::new(end * ratio.clamp(0.0, 1.0), y(ms)));
            }
        }
        trace(&mut frame, &run, scale);
        vec![frame.into_geometry()]
    }
}

fn trace(frame: &mut Frame, points: &[Point], scale: f32) {
    match points {
        [] => {}
        [point] => frame.fill(&Path::circle(*point, 0.55 * scale), BLUE),
        [first, .., last] if points.iter().all(|point| point.y == first.y) => {
            frame.fill_rectangle(
                Point::new(first.x, first.y - 0.4 * scale),
                Size::new((last.x - first.x).max(scale), 0.8 * scale),
                BLUE,
            );
        }
        [first, rest @ ..] => frame.stroke(
            &Path::new(|path| {
                path.move_to(*first);
                for &point in rest {
                    path.line_to(point);
                }
            }),
            Stroke::default()
                .with_color(BLUE)
                .with_width(0.8 * scale)
                .with_line_cap(LineCap::Round)
                .with_line_join(LineJoin::Round),
        ),
    }
}
