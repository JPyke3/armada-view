use std::fs;

#[derive(Clone, Copy, Default)]
pub(super) struct Battery {
    pub percent: Option<u8>,
    pub status: Option<Status>,
    pub discharge_w: Option<f32>,
    pub remaining_s: Option<u64>,
    pub temp_c: Option<f32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Status {
    Charging,
    Discharging,
    Full,
    NotCharging,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Charging => "Charging",
            Self::Discharging => "Discharging",
            Self::Full => "Full",
            Self::NotCharging => "Not charging",
        }
    }
}

pub fn read_battery_percent() -> Option<u8> {
    read().percent
}

pub(super) fn read() -> Battery {
    let Ok(supplies) = fs::read_dir("/sys/class/power_supply") else {
        return Battery::default();
    };
    let mut batteries = supplies.flatten().filter_map(|entry| {
        let path = entry.path();
        if fs::read_to_string(path.join("type")).ok()?.trim() != "Battery" {
            return None;
        }
        Battery::from_uevent(&fs::read_to_string(path.join("uevent")).ok()?)
    });
    match (batteries.next(), batteries.next()) {
        (Some(battery), None) => battery,
        _ => Battery::default(),
    }
}

impl Battery {
    fn from_uevent(input: &str) -> Option<Self> {
        let field = |name| {
            input.lines().find_map(|line| {
                let (key, value) = line.strip_prefix("POWER_SUPPLY_")?.split_once('=')?;
                (key == name).then_some(value)
            })
        };
        if field("PRESENT") == Some("0") || field("SCOPE") == Some("Device") {
            return None;
        }
        let number = |key| field(key)?.parse::<i64>().ok();
        let capacity = field("CAPACITY")
            .and_then(|value| value.parse::<u8>().ok())
            .filter(|&percent| percent <= 100);
        let percent = capacity.or_else(|| {
            for (now, full) in [("ENERGY_NOW", "ENERGY_FULL"), ("CHARGE_NOW", "CHARGE_FULL")] {
                if let Some((now, full)) = number(now).zip(number(full)) {
                    if full > 0 && (0..=full).contains(&now) {
                        return Some((100.0 * now as f64 / full as f64).round() as u8);
                    }
                }
            }
            None
        });
        let status = match field("STATUS") {
            Some("Charging") => Some(Status::Charging),
            Some("Discharging") => Some(Status::Discharging),
            Some("Full") => Some(Status::Full),
            Some("Not charging") => Some(Status::NotCharging),
            _ => None,
        };
        let (discharge_w, remaining_s) = if status == Some(Status::Discharging) {
            let power = number("POWER_NOW")
                .map(|micro_watts| micro_watts.unsigned_abs() as f32 / 1_000_000.0)
                .or_else(|| {
                    let volts = number("VOLTAGE_NOW").filter(|&v| v > 0)? as f32 / 1_000_000.0;
                    let amps = number("CURRENT_NOW")?.unsigned_abs() as f32 / 1_000_000.0;
                    Some(volts * amps)
                });
            let time = number("TIME_TO_EMPTY_NOW")
                .filter(|&seconds| seconds > 0)
                .map(|seconds| seconds as u64);
            (power, time)
        } else {
            (None, None)
        };
        Some(Self {
            percent,
            status,
            discharge_w,
            remaining_s,
            temp_c: number("TEMP")
                .filter(|temp| (-500..=1500).contains(temp))
                .map(|temp| temp as f32 / 10.0),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_device_battery_units_and_does_not_estimate_runtime() {
        let battery = Battery::from_uevent(
            "POWER_SUPPLY_ENERGY_NOW=7200000\nPOWER_SUPPLY_ENERGY_FULL=10000000\n\
             POWER_SUPPLY_STATUS=Discharging\nPOWER_SUPPLY_CURRENT_NOW=-1000000\n\
             POWER_SUPPLY_VOLTAGE_NOW=8400000\nPOWER_SUPPLY_TEMP=340\n",
        )
        .unwrap();
        assert_eq!(battery.percent, Some(72));
        assert_eq!(battery.discharge_w, Some(8.4));
        assert_eq!(battery.temp_c, Some(34.0));
        assert_eq!(battery.remaining_s, None);
    }

    #[test]
    fn ignores_accessories_and_only_shows_remaining_time_while_discharging() {
        assert!(Battery::from_uevent("POWER_SUPPLY_SCOPE=Device\n").is_none());
        let read = |status| {
            Battery::from_uevent(&format!(
                "POWER_SUPPLY_STATUS={status}\nPOWER_SUPPLY_TIME_TO_EMPTY_NOW=9660\n\
                 POWER_SUPPLY_POWER_NOW=0\nPOWER_SUPPLY_CAPACITY=0\n"
            ))
            .unwrap()
        };
        assert_eq!(read("Charging").remaining_s, None);
        assert_eq!(read("Discharging").remaining_s, Some(9660));
        assert_eq!(read("Discharging").discharge_w, Some(0.0));
        assert_eq!(read("Discharging").percent, Some(0));
    }
}
