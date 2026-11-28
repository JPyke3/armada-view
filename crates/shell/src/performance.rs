mod telemetry;
mod view;

use std::collections::VecDeque;
use std::time::{Duration, Instant};
use telemetry::Telemetry;

pub use view::performance;

const WINDOW: Duration = Duration::from_secs(12);
const MAX_SAMPLES: usize = 61;

#[derive(Debug, Clone, Copy, Default)]
struct Metrics {
    fps: Option<f32>,
    frame_ms: Option<f32>,
    gpu: Option<f32>,
    cpu: Option<f32>,
    ram_gib: Option<f32>,
}

struct Sample {
    at: Instant,
    metrics: Metrics,
}

#[derive(Default)]
pub struct Performance {
    telemetry: Telemetry,
    history: VecDeque<Sample>,
    source: Source,
    last_poll: Option<Instant>,
}

#[derive(Default, PartialEq, Eq)]
enum Source {
    #[default]
    System,
    MangoHud,
}

impl Performance {
    pub fn poll(&mut self, now: Instant, active: bool) {
        if !active {
            self.history.clear();
            self.source = Source::System;
            self.last_poll = None;
            self.telemetry.reset();
            return;
        }

        if self
            .last_poll
            .is_some_and(|last| now.duration_since(last) < Duration::from_millis(100))
        {
            return;
        }
        self.last_poll = Some(now);
        let (sample, log) = self.telemetry.read(now);
        if let Some(mut log) = log {
            if let Some(latest) = log.back_mut() {
                latest.metrics = sample.metrics;
            }
            self.history = log;
            self.source = Source::MangoHud;
        } else {
            if self.source != Source::System {
                self.history.clear();
                self.source = Source::System;
            }
            while self.history.front().is_some_and(|entry| {
                self.history.len() >= MAX_SAMPLES || now.duration_since(entry.at) > WINDOW
            }) {
                self.history.pop_front();
            }
            self.history.push_back(sample);
        }
    }
}
