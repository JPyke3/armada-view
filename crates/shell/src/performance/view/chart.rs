use super::super::{telemetry::Pacing, WINDOW};
use super::{copy, AMBER, MINT};
use crate::style::{MUTED, OUTLINE};
use crate::Message;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use iced::widget::{column, container, row};
use iced::{mouse, Element, Fill, Point, Rectangle, Renderer, Size, Theme};
use std::time::Duration;

const GAP: Duration = Duration::from_millis(600);

pub(super) fn chart(pacing: &Pacing, scale: f32) -> Element<'_, Message> {
    let height = 137.0 * scale;
    let target = pacing.limit.map(|fps| 1_000.0 / f32::from(fps));
    let peak = pacing
        .history
        .iter()
        .filter_map(|sample| sample.ms)
        .chain(target)
        .reduce(f32::max);
    let Some(peak) = peak else {
        return container(copy("No frame times reported", 27.0, MUTED, scale))
            .center_x(Fill)
            .center_y(height)
            .into();
    };
    let max = (peak / 20.0).ceil().max(2.0) * 20.0;
    let label = |ms: f32| {
        container(copy(format!("{ms:.1} ms"), 27.0, MUTED, scale))
            .width(152.0 * scale)
            .height(46.0 * scale)
            .align_x(Horizontal::Right)
            .align_y(Vertical::Center)
    };
    row![
        Canvas::new(FrameChart {
            pacing,
            scale,
            max,
            target
        })
        .width(Fill)
        .height(height),
        column![label(max), label(max / 2.0)].spacing(9.5 * scale),
    ]
    .into()
}

struct FrameChart<'a> {
    pacing: &'a Pacing,
    scale: f32,
    max: f32,
    target: Option<f32>,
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
        let top = 23.0 * scale;
        let bottom = bounds.height - 3.0 * scale;
        let y = |ms| bottom - (bottom - top) * ms / self.max;
        for ms in [self.max, self.max / 2.0] {
            frame.fill_rectangle(Point::new(0.0, y(ms)), Size::new(end, scale), OUTLINE);
        }
        if let Some(ms) = self.target {
            frame.fill_rectangle(Point::new(0.0, y(ms)), Size::new(end, 1.5 * scale), AMBER);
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
        vec![frame.into_geometry()]
    }
}

fn trace(frame: &mut Frame, points: &[Point], scale: f32) {
    match points {
        [] => {}
        [point] => frame.fill(&Path::circle(*point, 2.3 * scale), MINT),
        [first, .., last] if points.iter().all(|point| point.y == first.y) => {
            frame.fill_rectangle(
                Point::new(first.x, first.y - 1.5 * scale),
                Size::new((last.x - first.x).max(scale), 3.0 * scale),
                MINT,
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
                .with_color(MINT)
                .with_width(3.0 * scale)
                .with_line_cap(LineCap::Round)
                .with_line_join(LineJoin::Round),
        ),
    }
}
