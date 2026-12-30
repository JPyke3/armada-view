use super::telemetry::{bounded, Device, GpuMemory};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const SENSOR_INTERVAL: Duration = Duration::from_secs(1);

pub(super) struct Sensors {
    cpu_clocks: Vec<PathBuf>,
    cpu_temps: Vec<PathBuf>,
    gpu_temps: Vec<PathBuf>,
    gpu: GpuSensors,
    cached: Option<(Instant, Readings)>,
}

#[derive(Clone, Copy)]
struct Readings {
    cpu_mhz: Option<f32>,
    clocks: [Option<f32>; 8],
    cpu_c: Option<f32>,
    gpu_load: Option<f32>,
    gpu_mhz: Option<f32>,
    gpu_c: Option<f32>,
}

impl Sensors {
    pub(super) fn discover() -> Self {
        let cpu_clocks = entries("/sys/devices/system/cpu/cpufreq")
            .filter(|entry| {
                entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| name.strip_prefix("policy").is_some_and(is_index))
            })
            .map(|entry| entry.path().join("scaling_cur_freq"))
            .collect();
        let mut cpu_temps = Vec::new();
        let mut gpu_temps = Vec::new();
        for entry in entries("/sys/class/thermal").filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.strip_prefix("thermal_zone").is_some_and(is_index))
        }) {
            let path = entry.path();
            let Ok(label) = fs::read_to_string(path.join("type")) else {
                continue;
            };
            match thermal_group(label.trim()) {
                Some(ThermalGroup::Cpu) => cpu_temps.push(path.join("temp")),
                Some(ThermalGroup::Gpu) => gpu_temps.push(path.join("temp")),
                None => {}
            }
        }
        Self {
            cpu_clocks,
            cpu_temps,
            gpu_temps,
            gpu: GpuSensors::discover(),
            cached: None,
        }
    }

    pub(super) fn apply(&mut self, now: Instant, device: &mut Device) {
        let values = match self.cached {
            Some((at, values)) if now.saturating_duration_since(at) < SENSOR_INTERVAL => values,
            _ => {
                let values = Readings {
                    cpu_mhz: highest(&self.cpu_clocks, 1.0, 20_000_000.0).map(|khz| khz / 1_000.0),
                    clocks: std::array::from_fn(|i| {
                        device.cores[i]?;
                        let path =
                            format!("/sys/devices/system/cpu/cpu{i}/cpufreq/scaling_cur_freq");
                        read_number(Path::new(&path), 1.0, 20_000_000.0).map(|khz| khz / 1_000.0)
                    }),
                    cpu_c: hottest(&self.cpu_temps),
                    gpu_load: self.gpu.load(),
                    gpu_mhz: self.gpu.clock_mhz(),
                    gpu_c: hottest(&self.gpu_temps),
                };
                self.cached = Some((now, values));
                values
            }
        };
        for (core, clock) in device.cores.iter_mut().zip(values.clocks) {
            if let Some(core) = core {
                core.mhz = clock;
            }
        }
        device.cpu.mhz = values.cpu_mhz.or(device.cpu.mhz);
        device.cpu.temp_c = values.cpu_c.or(device.cpu.temp_c);
        device.gpu.load = values.gpu_load.or(device.gpu.load);
        device.gpu.mhz = values.gpu_mhz.or(device.gpu.mhz);
        device.gpu.temp_c = values.gpu_c.or(device.gpu.temp_c);
        if self.gpu.shared_memory {
            device.memory.gpu = Some(GpuMemory::Shared);
        }
    }
}

fn entries(path: &str) -> impl Iterator<Item = fs::DirEntry> {
    fs::read_dir(path).ok().into_iter().flatten().flatten()
}

fn read_number(path: &Path, min: f32, max: f32) -> Option<f32> {
    let value = fs::read_to_string(path).ok()?;
    bounded(value.trim(), min, max)
}

fn highest(paths: &[PathBuf], min: f32, max: f32) -> Option<f32> {
    paths
        .iter()
        .filter_map(|path| read_number(path, min, max))
        .reduce(f32::max)
}

fn hottest(paths: &[PathBuf]) -> Option<f32> {
    highest(paths, -50_000.0, 150_000.0).map(|millidegrees| millidegrees / 1_000.0)
}

fn is_index(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ThermalGroup {
    Cpu,
    Gpu,
}

fn thermal_group(label: &str) -> Option<ThermalGroup> {
    let stem = label
        .strip_suffix("-thermal")
        .or_else(|| label.strip_suffix("_thermal"))?;
    let mut words = stem.split(['-', '_']);
    let name = words.next()?;
    if ["cpu", "cpuss"]
        .into_iter()
        .any(|prefix| name.strip_prefix(prefix).is_some_and(is_index))
    {
        match (words.next(), words.next()) {
            (None | Some("top" | "middle" | "bottom"), None) => Some(ThermalGroup::Cpu),
            _ => None,
        }
    } else if name == "gpuss" && words.next().is_some_and(is_index) && words.next().is_none() {
        Some(ThermalGroup::Gpu)
    } else {
        None
    }
}

#[derive(Default)]
struct GpuSensors {
    busy: Option<PathBuf>,
    clock_hz: Option<PathBuf>,
    shared_memory: bool,
}

impl GpuSensors {
    fn discover() -> Self {
        let kgsl = Path::new("/sys/class/kgsl/kgsl-3d0");
        if kgsl.exists() {
            return Self {
                busy: Some(kgsl.join("gpu_busy_percentage")),
                clock_hz: Some(kgsl.join("devfreq/cur_freq")),
                shared_memory: true,
            };
        }
        if let Some(adreno) = entries("/sys/class/devfreq").find(|entry| {
            fs::read_link(entry.path().join("device/driver"))
                .is_ok_and(|driver| driver.ends_with("adreno"))
        }) {
            return Self {
                clock_hz: Some(adreno.path().join("cur_freq")),
                shared_memory: true,
                ..Self::default()
            };
        }
        let busy = entries("/sys/class/drm")
            .filter_map(|entry| {
                let number = entry
                    .file_name()
                    .to_str()?
                    .strip_prefix("card")?
                    .parse::<u32>()
                    .ok()?;
                let path = entry.path().join("device/gpu_busy_percent");
                path.exists().then_some((number, path))
            })
            .min()
            .map(|(_, path)| path);
        Self {
            busy,
            ..Self::default()
        }
    }

    fn load(&self) -> Option<f32> {
        let value = fs::read_to_string(self.busy.as_ref()?).ok()?;
        bounded(value.trim().trim_end_matches('%').trim_end(), 0.0, 100.0)
    }

    fn clock_mhz(&self) -> Option<f32> {
        read_number(self.clock_hz.as_ref()?, 1.0, 20_000_000_000.0).map(|hz| hz / 1_000_000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thor_thermal_labels_exclude_unrelated_sensors() {
        assert_eq!(thermal_group("cpuss2-thermal"), Some(ThermalGroup::Cpu));
        assert_eq!(
            thermal_group("cpu6-bottom-thermal"),
            Some(ThermalGroup::Cpu)
        );
        assert_eq!(thermal_group("gpuss-0-thermal"), Some(ThermalGroup::Gpu));
        assert_eq!(thermal_group("gpuss_7_thermal"), Some(ThermalGroup::Gpu));
        for label in [
            "battery",
            "mem-thermal",
            "cpu-board-thermal",
            "gpuss-thermal",
        ] {
            assert_eq!(thermal_group(label), None);
        }
    }
}
