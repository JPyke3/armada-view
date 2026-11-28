use armada_view_core::VisiblePhase;
use std::time::{Duration, Instant};

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60);

enum Activity {
    Active { last_interaction: Instant },
    Ambient,
}

pub struct Idle {
    activity: Activity,
    timeout: Duration,
}

impl Idle {
    pub fn from_env() -> Self {
        let value = std::env::var("ARMADA_VIEW_AMBIENT_SECONDS").ok();
        Self::new(Instant::now(), timeout(value.as_deref()))
    }

    fn new(now: Instant, timeout: Duration) -> Self {
        Self {
            activity: Activity::Active {
                last_interaction: now,
            },
            timeout,
        }
    }

    pub fn interact(&mut self, now: Instant) {
        self.activity = Activity::Active {
            last_interaction: now,
        };
    }

    pub fn poll(&mut self, now: Instant, previous: VisiblePhase, current: VisiblePhase) {
        if current != VisiblePhase::Presenting {
            return;
        }
        if previous != VisiblePhase::Presenting {
            self.interact(now);
            return;
        }
        if let Activity::Active { last_interaction } = self.activity {
            if now.duration_since(last_interaction) >= self.timeout {
                self.activity = Activity::Ambient;
            }
        }
    }

    pub fn is_ambient(&self) -> bool {
        matches!(self.activity, Activity::Ambient)
    }
}

fn timeout(value: Option<&str>) -> Duration {
    value
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|&seconds| seconds > 0)
        .map(Duration::from_secs)
        .unwrap_or(DEFAULT_TIMEOUT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use VisiblePhase::{OutputDark, Presenting, Starting, Suspended};

    #[test]
    fn interaction_restores_active_mode_and_restarts_timeout() {
        let start = Instant::now();
        let delay = Duration::from_secs(60);
        let mut idle = Idle::new(start, delay);
        idle.poll(start, Starting, Presenting);
        idle.poll(
            start + delay - Duration::from_millis(1),
            Presenting,
            Presenting,
        );
        assert!(!idle.is_ambient());
        idle.poll(start + delay, Presenting, Presenting);
        assert!(idle.is_ambient());

        let wake = start + delay;
        idle.interact(wake);
        assert!(!idle.is_ambient());
        idle.poll(
            wake + delay - Duration::from_millis(1),
            Presenting,
            Presenting,
        );
        assert!(!idle.is_ambient());
        idle.poll(wake + delay, Presenting, Presenting);
        assert!(idle.is_ambient());
    }

    #[test]
    fn entering_presentation_starts_a_fresh_idle_timeout() {
        let start = Instant::now();
        let delay = Duration::from_secs(1);
        let mut idle = Idle::new(start, delay);

        let first_presentation = start + delay * 3;
        idle.poll(first_presentation, Starting, Presenting);
        assert!(!idle.is_ambient());
        idle.poll(first_presentation + delay, Presenting, Presenting);
        assert!(idle.is_ambient());

        let mut now = first_presentation + delay * 2;
        for phase in [Suspended, OutputDark] {
            idle.poll(now, Presenting, phase);
            now += delay * 3;
            idle.poll(now, phase, Presenting);
            assert!(!idle.is_ambient());
            now += delay;
            idle.poll(now, Presenting, Presenting);
            assert!(idle.is_ambient());
            now += delay;
        }
    }

    #[test]
    fn timeout_override_requires_positive_whole_seconds() {
        for value in [
            None,
            Some(""),
            Some("0"),
            Some("-3"),
            Some("1.5"),
            Some("abc"),
            Some("18446744073709551616"),
        ] {
            assert_eq!(timeout(value), Duration::from_secs(60));
        }
        assert_eq!(timeout(Some("3")), Duration::from_secs(3));
    }
}
