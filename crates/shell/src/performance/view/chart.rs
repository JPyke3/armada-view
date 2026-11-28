use super::super::{Metrics, Performance, WINDOW};
use iced::widget::{svg, Svg};
use iced::{Color, ContentFit};
use std::fmt::Write;
use std::time::Duration;

const WIDTH: f32 = 1000.0;
const GRID: &str = "#25384d";
const SIXTY_FPS_MS: f32 = 1000.0 / 60.0;

pub(super) fn chart(
    state: &Performance,
    metric: fn(Metrics) -> Option<f32>,
    max: f32,
    ink: Color,
    show_target: bool,
) -> Svg<'static> {
    let [r, g, b, _] = ink.into_rgba8();
    let ink = format!("#{r:02x}{g:02x}{b:02x}");
    let height = if show_target { 250.0 } else { 190.0 };
    let (left, right, top, bottom) = (6.0, WIDTH - 6.0, 11.0, height - 10.0);
    let x = |ratio: f32| left + (right - left) * ratio;
    let y = |value: f32| bottom - (bottom - top) * (value / max).clamp(0.0, 1.0);
    let mut image = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{height}">
        <defs><linearGradient id="area" x1="0" y1="{top}" x2="0" y2="{bottom}" gradientUnits="userSpaceOnUse">
          <stop offset="0" stop-color="{ink}" stop-opacity=".38"/>
          <stop offset="1" stop-color="{ink}" stop-opacity=".04"/>
        </linearGradient></defs>"#,
    );
    for ratio in [0.0, 0.5, 1.0] {
        let py = y(max * ratio);
        if !show_target || ratio != 0.5 || (max / 2.0 - SIXTY_FPS_MS).abs() > 0.1 {
            let _ = write!(
                image,
                r#"<path d="M{left} {py}H{right}" stroke="{GRID}" stroke-width="2"/>"#
            );
        }
    }
    if show_target {
        for ratio in [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0] {
            let px = x(ratio);
            let _ = write!(image, r#"<path d="M{px} {top}V{bottom}" stroke="{GRID}"/>"#);
        }
        let py = y(SIXTY_FPS_MS);
        let _ = write!(
            image,
            r##"<path d="M{left} {py}H{right}" stroke="#a2b4cf" stroke-opacity=".65" stroke-dasharray="5 6"/>"##
        );
    }

    if let Some(latest) = state.history.back() {
        let mut previous = None;
        let mut points = Vec::with_capacity(state.history.len());
        for sample in &state.history {
            if previous.is_some_and(|at| sample.at.duration_since(at) > Duration::from_millis(600))
            {
                points.push(None);
            }
            previous = Some(sample.at);
            let age = latest.at.duration_since(sample.at).as_secs_f32();
            points.push(
                metric(sample.metrics).map(|value| (x(1.0 - age / WINDOW.as_secs_f32()), y(value))),
            );
        }
        for run in points.split(Option::is_none) {
            let mut series = run.iter().filter_map(|point| *point);
            let Some((first_x, first_y)) = series.next() else {
                continue;
            };
            if run.len() == 1 {
                let _ = write!(
                    image,
                    r#"<circle cx="{first_x}" cy="{first_y}" r="4" fill="{ink}"/>"#
                );
                continue;
            }
            let mut path = format!("M{first_x:.2} {first_y:.2}");
            for (px, py) in series {
                let _ = write!(path, "L{px:.2} {py:.2}");
            }
            let width = if show_target { 2.5 } else { 5.0 };
            let _ = write!(
                image,
                r#"<path d="{path}V{bottom}H{first_x:.2}Z" fill="url(#area)"/>
                <path d="{path}" fill="none" stroke="{ink}" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round"/>"#
            );
        }
        if let Some(Some((px, py))) = points.last() {
            let radius = if show_target { 4 } else { 8 };
            let _ = write!(
                image,
                r##"<circle cx="{px}" cy="{py}" r="{radius}" stroke="#0b1524" stroke-width="2" fill="{ink}"/>"##
            );
        }
    }
    image.push_str("</svg>");
    svg(svg::Handle::from_memory(image.into_bytes())).content_fit(ContentFit::Fill)
}
