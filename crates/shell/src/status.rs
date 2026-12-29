use crate::icons::Icon;
use crate::{navigation, style, Message};
use iced::alignment::Vertical;
use iced::widget::{container, row, text, Space};
use iced::{Element, Fill, Size};
use std::process::Command;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Status {
    clock: String,
    charge: Option<u8>,
    sampled: Option<Instant>,
}

impl Status {
    pub fn poll(&mut self, now: Instant) {
        if self
            .sampled
            .is_some_and(|sampled| now.duration_since(sampled) < Duration::from_secs(5))
        {
            return;
        }
        self.sampled = Some(now);
        self.clock = Command::new("date")
            .arg("+%X")
            .output()
            .ok()
            .filter(|output| output.status.success())
            .and_then(|output| String::from_utf8(output.stdout).ok())
            .map_or_else(String::new, |value| minutes(value.trim()));
        self.charge = crate::performance::read_battery_percent();
    }

    pub fn view(&self, size: Size) -> Element<'_, Message> {
        let scale = navigation::scale(size);
        let mark = crate::icons::icon(Icon::Armada, style::INK, 64.0 * scale);
        let mut readings = row![mark, Space::with_width(Fill)]
            .spacing(18.0 * scale)
            .align_y(Vertical::Center);
        if !self.clock.is_empty() {
            readings = readings.push(text(&self.clock).size(31.0 * scale).color(style::INK));
        }
        if let Some(charge) = self.charge {
            if !self.clock.is_empty() {
                readings = readings.push(
                    container(Space::new(scale, 25.0 * scale))
                        .style(|_| container::Style::from(style::MUTED)),
                );
            }
            let battery = match charge {
                0..=5 => Icon::Battery,
                6..=33 => Icon::BatteryLow,
                34..=66 => Icon::BatteryMedium,
                _ => Icon::BatteryFull,
            };
            readings = readings
                .push(
                    text(format!("{charge}%"))
                        .size(31.0 * scale)
                        .color(style::INK),
                )
                .push(crate::icons::icon(battery, style::INK, 48.0 * scale));
        }
        container(readings)
            .width(Fill)
            .center_y(navigation::status_height(size))
            .padding(iced::Padding::ZERO.left(45.0 * scale).right(54.0 * scale))
            .into()
    }
}

fn minutes(clock: &str) -> String {
    let Some((hours_minutes, seconds_period)) = clock.rsplit_once(':') else {
        return clock.to_owned();
    };
    if !hours_minutes.contains(':')
        || !seconds_period
            .as_bytes()
            .get(..2)
            .is_some_and(|digits| digits.iter().all(u8::is_ascii_digit))
    {
        return clock.to_owned();
    }
    format!("{hours_minutes}{}", &seconds_period[2..])
}

#[cfg(test)]
mod tests {
    use super::minutes;

    #[test]
    fn omits_seconds_without_changing_the_local_hour_format() {
        assert_eq!(minutes("21:41:30"), "21:41");
        assert_eq!(minutes("09:41:30 PM"), "09:41 PM");
        assert_eq!(minutes("PM 09:41:30"), "PM 09:41");
        assert_eq!(minutes("21h41"), "21h41");
    }
}
