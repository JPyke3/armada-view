use armada_view_core::VisiblePhase;
use std::time::{Duration, Instant};

enum Activity {
    Active { last_interaction: Instant },
    Ambient { since: Instant },
}

pub struct Idle {
    activity: Activity,
}

impl Idle {
    pub fn new(now: Instant) -> Self {
        Self {
            activity: Activity::Active {
                last_interaction: now,
            },
        }
    }

    pub fn interact(&mut self, now: Instant) {
        self.activity = Activity::Active {
            last_interaction: now,
        };
    }

    pub fn poll(
        &mut self,
        now: Instant,
        previous: VisiblePhase,
        current: VisiblePhase,
        timeout: Duration,
    ) {
        if current != VisiblePhase::Presenting {
            return;
        }
        if previous != VisiblePhase::Presenting {
            self.interact(now);
            return;
        }
        if let Activity::Active { last_interaction } = self.activity {
            if now.duration_since(last_interaction) >= timeout {
                self.preview(now);
            }
        }
    }

    pub fn preview(&mut self, now: Instant) {
        self.activity = Activity::Ambient { since: now };
    }

    pub fn ambient_since(&self) -> Option<Instant> {
        match self.activity {
            Activity::Ambient { since } => Some(since),
            Activity::Active { .. } => None,
        }
    }

    pub fn is_ambient(&self) -> bool {
        self.ambient_since().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use VisiblePhase::{OutputDark, Presenting, Starting, Suspended};

    #[test]
    fn interaction_restores_active_mode_and_restarts_timeout() {
        let start = Instant::now();
        let delay = Duration::from_secs(60);
        let mut idle = Idle::new(start);
        idle.poll(start, Starting, Presenting, delay);
        idle.poll(
            start + delay - Duration::from_millis(1),
            Presenting,
            Presenting,
            delay,
        );
        assert!(!idle.is_ambient());
        idle.poll(start + delay, Presenting, Presenting, delay);
        assert!(idle.is_ambient());

        let wake = start + delay;
        idle.interact(wake);
        assert!(!idle.is_ambient());
        idle.poll(
            wake + delay - Duration::from_millis(1),
            Presenting,
            Presenting,
            delay,
        );
        assert!(!idle.is_ambient());
        idle.poll(wake + delay, Presenting, Presenting, delay);
        assert!(idle.is_ambient());
    }

    #[test]
    fn entering_presentation_starts_a_fresh_idle_timeout() {
        let start = Instant::now();
        let delay = Duration::from_secs(1);
        let mut idle = Idle::new(start);

        let first_presentation = start + delay * 3;
        idle.poll(first_presentation, Starting, Presenting, delay);
        assert!(!idle.is_ambient());
        idle.poll(first_presentation + delay, Presenting, Presenting, delay);
        assert!(idle.is_ambient());

        let mut now = first_presentation + delay * 2;
        for phase in [Suspended, OutputDark] {
            idle.poll(now, Presenting, phase, delay);
            now += delay * 3;
            idle.poll(now, phase, Presenting, delay);
            assert!(!idle.is_ambient());
            now += delay;
            idle.poll(now, Presenting, Presenting, delay);
            assert!(idle.is_ambient());
            now += delay;
        }
    }
}
