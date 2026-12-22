mod battery;
mod sensors;
mod telemetry;
mod view;

use battery::Battery;
use std::time::{Duration, Instant};
use telemetry::{Device, Pacing, Telemetry};

pub use battery::read_battery_percent;
pub use view::performance;

const WINDOW: Duration = Duration::from_secs(12);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    Frame,
    Compute,
    Memory,
    Battery,
}

#[derive(Default)]
pub struct Performance {
    section: Section,
    game: Option<Game>,
    telemetry: Telemetry,
    pacing: Option<Pacing>,
    device: Device,
    battery: Battery,
    last_poll: Option<Instant>,
    last_battery_poll: Option<Instant>,
}

#[derive(Clone, Copy)]
struct Game {
    id: u32,
    since: Instant,
}

impl Performance {
    pub fn select(&mut self, section: Section) {
        self.section = section;
    }

    /// Binds frame telemetry to the active game.
    pub fn set_game(&mut self, game: Option<u32>) {
        let game = game.filter(|&id| id != 0);
        if self.game.map(|game| game.id) != game {
            self.game = game.map(|id| Game {
                id,
                since: Instant::now(),
            });
            self.clear_samples();
        }
    }

    pub fn resume(&mut self, now: Instant) {
        if let Some(game) = &mut self.game {
            game.since = now;
        }
        self.clear_samples();
    }

    fn clear_samples(&mut self) {
        self.pacing = None;
        self.device = Device::default();
        self.battery = Battery::default();
        self.last_poll = None;
        self.last_battery_poll = None;
        self.telemetry.reset();
    }

    pub fn battery_percent(&self) -> Option<u8> {
        self.battery.percent
    }

    pub fn poll(&mut self, now: Instant, active: bool) {
        if !active {
            self.clear_samples();
            return;
        }
        if self
            .last_battery_poll
            .is_none_or(|last| now.saturating_duration_since(last) >= Duration::from_secs(2))
        {
            self.battery = battery::read();
            self.last_battery_poll = Some(now);
        }
        if self
            .last_poll
            .is_some_and(|last| now.saturating_duration_since(last) < Duration::from_millis(100))
        {
            return;
        }
        self.last_poll = Some(now);
        (self.device, self.pacing) = self.telemetry.read(now, self.game);
    }
}
