use super::super::{telemetry::Pacing, WINDOW};
use super::{AMBER, MINT};
use crate::style::{MUTED, OUTLINE};
use crate::Message;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use iced::{mouse, Fill, Point, Rectangle, Renderer, Theme};
use std::time::Duration;

const GAP: Duration = Duration::from_millis(600);

pub(super) fn chart(pacing: &Pacing, scale: f32) -> Canvas<FrameChart<'_>, Message> {
    Canvas::new(FrameChart { pacing, scale })
        .width(Fill)
        .height(137.0 * scale)
}

pub(super) struct FrameChart<'a> {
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
        let mut frame = Frame::new(renderer, bounds.size());
        let scale = self.scale;
        let end = (bounds.width - 152.0 * scale).max(0.0);
        let top = 23.0 * scale;
        let bottom = bounds.height - 3.0 * scale;
        let target = self.pacing.limit.map(|fps| 1_000.0 / f32::from(fps));
        let peak = self
            .pacing
            .history
            .iter()
            .filter_map(|sample| sample.ms)
            .chain(target)
            .reduce(f32::max);
        if let Some(peak) = peak {
            let max = (peak / 20.0).ceil().max(2.0) * 20.0;
            let y = |ms| bottom - (bottom - top) * ms / max;
            for ms in [max, max / 2.0] {
                let y = y(ms);
                frame.stroke(
                    &Path::line(Point::new(0.0, y), Point::new(end, y)),
                    Stroke::default().with_color(OUTLINE).with_width(scale),
                );
                label(
                    &mut frame,
                    format!("{ms:.1} ms"),
                    Point::new(bounds.width, y),
                    Horizontal::Right,
                    scale,
                );
            }

            if let Some(ms) = target {
                frame.stroke(
                    &Path::line(Point::new(0.0, y(ms)), Point::new(end, y(ms))),
                    Stroke::default().with_color(AMBER).with_width(1.5 * scale),
                );
            }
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
                    let age = self.pacing.now.saturating_duration_since(sample.at);
                    let ratio = 1.0 - age.as_secs_f32() / WINDOW.as_secs_f32();
                    run.push(Point::new(end * ratio.clamp(0.0, 1.0), y(ms)));
                }
            }
            trace(&mut frame, &run, scale);
        } else {
            label(
                &mut frame,
                "No frame times reported".to_owned(),
                Point::new(bounds.width / 2.0, bounds.height / 2.0),
                Horizontal::Center,
                scale,
            );
        }
        vec![frame.into_geometry()]
    }
}

fn label(frame: &mut Frame, content: String, position: Point, align: Horizontal, scale: f32) {
    frame.fill_text(canvas::Text {
        content,
        position,
        color: MUTED,
        size: (27.0 * scale).into(),
        horizontal_alignment: align,
        vertical_alignment: Vertical::Center,
        ..canvas::Text::default()
    });
}

fn trace(frame: &mut Frame, points: &[Point], scale: f32) {
    match points {
        [] => {}
        [point] => frame.fill(&Path::circle(*point, 2.3 * scale), MINT),
        [first, rest @ ..] => frame.stroke(
            &Path::new(|path| {
                path.move_to(*first);
                for &point in rest {
                    path.line_to(point);
                }
            }),
            Stroke::default()
                .with_color(MINT)
                .with_width(3.0 * scale)
                .with_line_cap(LineCap::Round)
                .with_line_join(LineJoin::Round),
        ),
    }
}
