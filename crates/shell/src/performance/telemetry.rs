use super::{Game, WINDOW};
use std::cell::OnceCell;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const LOG_TIMEOUT: Duration = Duration::from_secs(3);
const HEADER_LIMIT: u64 = 4 * 1024;
const TAIL_LIMIT: u64 = 256 * 1024;

#[derive(Clone, Copy, Default)]
pub(super) struct Processor {
    pub load: Option<f32>,
    pub mhz: Option<f32>,
    pub temp_c: Option<f32>,
    pub watts: Option<f32>,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Memory {
    pub ram_used: Option<f32>,
    pub ram_total: Option<f32>,
    pub game_rss: Option<f32>,
    pub swap_used: Option<f32>,
    pub swap_total: Option<f32>,
    pub gpu: Option<GpuMemory>,
}

#[derive(Clone, Copy)]
pub(super) enum GpuMemory {
    Shared,
    Used(f32),
}

#[derive(Clone, Copy, Default)]
pub(super) struct Device {
    pub cpu: Processor,
    pub gpu: Processor,
    pub memory: Memory,
}

pub(super) struct FrameSample {
    pub at: Instant,
    pub ms: Option<f32>,
}

pub(super) struct Pacing {
    pub now: Instant,
    pub fps: Option<f32>,
    pub frame_ms: Option<f32>,
    pub history: Vec<FrameSample>,
}

pub(super) struct Telemetry {
    log_dir: Option<PathBuf>,
    cpu: Option<CpuTime>,
    gpu: OnceCell<GpuSensors>,
}

impl Default for Telemetry {
    fn default() -> Self {
        Self {
            log_dir: std::env::var_os("ARMADA_VIEW_MANGOHUD_LOG_DIR")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .or_else(|| {
                    let home = std::env::var_os("HOME")?;
                    Some(PathBuf::from(home).join(".local/share/armada-view/mangohud"))
                }),
            cpu: None,
            gpu: OnceCell::new(),
        }
    }
}

impl Telemetry {
    pub(super) fn reset(&mut self) {
        self.cpu = None;
    }

    pub(super) fn read(&mut self, now: Instant, game: Option<Game>) -> (Device, Option<Pacing>) {
        let (mut device, pacing) = self
            .log_dir
            .as_deref()
            .zip(game)
            .and_then(|(dir, game)| latest_log(dir, now, game))
            .unwrap_or_default();

        let next = fs::read_to_string("/proc/stat")
            .ok()
            .and_then(|contents| CpuTime::parse(&contents));
        let cpu = self.cpu.zip(next).and_then(|(old, new)| new.usage(old));
        self.cpu = next;
        device.cpu.load = device.cpu.load.or(cpu);

        let gpu = self.gpu.get_or_init(GpuSensors::discover);
        device.gpu.load = device.gpu.load.or_else(|| gpu.load());
        device.gpu.mhz = device.gpu.mhz.or_else(|| gpu.clock_mhz());
        if gpu.shared_memory {
            device.memory.gpu = Some(GpuMemory::Shared);
        }
        if let Ok(contents) = fs::read_to_string("/proc/meminfo") {
            device.memory.read_system(&contents);
        }
        (device, pacing)
    }
}

fn latest_log(root: &Path, now: Instant, game: Game) -> Option<(Device, Option<Pacing>)> {
    let (_, path) = fs::read_dir(root.join(game.id.to_string()))
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let name = name.to_str()?;
            if !name.ends_with(".csv") || name.ends_with("_summary.csv") {
                return None;
            }
            let metadata = entry.metadata().ok()?;
            let modified = metadata.modified().ok()?;
            metadata.is_file().then(|| (modified, entry.path()))
        })
        .max()?;
    let file = File::open(path).ok()?;
    let metadata = file.metadata().ok()?;
    let age = metadata.modified().ok()?.elapsed().ok()?;
    let latest_at = now.checked_sub(age)?;
    if age > LOG_TIMEOUT || latest_at < game.since {
        return None;
    }
    read_log(
        file,
        metadata.len(),
        now,
        latest_at,
        game.since.max(now.checked_sub(WINDOW)?),
    )
}

fn read_log(
    mut file: impl Read + Seek,
    len: u64,
    now: Instant,
    latest_at: Instant,
    start: Instant,
) -> Option<(Device, Option<Pacing>)> {
    let mut head = Vec::new();
    (&mut file).take(HEADER_LIMIT).read_to_end(&mut head).ok()?;
    let (header_end, columns) = head
        .split_inclusive(|&byte| byte == b'\n')
        .scan(0, |offset, line| {
            *offset += line.len() as u64;
            Some((*offset, line))
        })
        .find_map(|(end, line)| {
            let line = std::str::from_utf8(line).ok()?.strip_suffix('\n')?;
            let fields: Vec<_> = line.trim_end().split(',').map(str::trim).collect();
            (fields.contains(&"fps") && fields.contains(&"frametime")).then_some((end, fields))
        })?;
    let offset = header_end.max(len.saturating_sub(TAIL_LIMIT));
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut tail = Vec::new();
    file.take(len - offset).read_to_end(&mut tail).ok()?;
    let tail = String::from_utf8_lossy(&tail);
    let (lines, _) = tail.rsplit_once('\n')?;
    let lines = if offset == header_end {
        lines
    } else {
        lines.split_once('\n')?.1
    };
    let mut rows = lines.lines().rev();
    let latest = rows.next()?;
    if latest.split(',').count() != columns.len() {
        return None;
    }
    let value = |name: &str| field(&columns, latest, name);
    let frame_ms = frame_duration(value("frametime"));
    let fps = value("fps")
        .and_then(|value| bounded(value, 0.0, 10_000.0))
        .filter(|&fps| fps > 0.0 || frame_ms.is_some());
    let device = logged_device(value);
    let pacing = if fps.is_some() || frame_ms.is_some() {
        let mut history = vec![FrameSample {
            at: latest_at,
            ms: frame_ms,
        }];
        if let Some(latest_elapsed) = elapsed(value("elapsed")) {
            let mut newer = latest_elapsed;
            for row in rows {
                let Some(time) = elapsed(field(&columns, row, "elapsed")) else {
                    break;
                };
                if time >= newer {
                    break;
                }
                let Some(at) = latest_at.checked_sub(Duration::from_nanos(latest_elapsed - time))
                else {
                    break;
                };
                if at < start {
                    break;
                }
                history.push(FrameSample {
                    at,
                    ms: frame_duration(field(&columns, row, "frametime")),
                });
                newer = time;
            }
            history.reverse();
        }
        Some(Pacing {
            now,
            fps,
            frame_ms,
            history,
        })
    } else {
        None
    };
    Some((device, pacing))
}

fn field<'a>(columns: &[&str], row: &'a str, key: &str) -> Option<&'a str> {
    let index = columns.iter().position(|&column| column == key)?;
    row.split(',').nth(index).map(str::trim)
}

fn elapsed(value: Option<&str>) -> Option<u64> {
    value?.parse().ok()
}

fn frame_duration(value: Option<&str>) -> Option<f32> {
    bounded(value?, 0.0, 60_000.0).filter(|&ms| ms > 0.0)
}

fn logged_device<'a>(field: impl Fn(&str) -> Option<&'a str>) -> Device {
    // MangoHud exports zero-filled sensor fields even when no sensor is available.
    let positive = |name, max| bounded(field(name)?, 0.0, max).filter(|&value| value > 0.0);
    let temp =
        |name| bounded(field(name)?, -50.0, 150.0).filter(|&value| value != 0.0 && value != -1.0);
    let memory = |name| bounded(field(name)?, 0.0, 65_536.0);
    Device {
        cpu: Processor {
            load: positive("cpu_load", 100.0),
            mhz: positive("cpu_mhz", 20_000.0),
            temp_c: temp("cpu_temp"),
            watts: positive("cpu_power", 1_000.0),
        },
        gpu: Processor {
            load: positive("gpu_load", 100.0),
            mhz: positive("gpu_core_clock", 20_000.0),
            temp_c: temp("gpu_temp"),
            watts: positive("gpu_power", 1_000.0),
        },
        memory: Memory {
            ram_used: memory("ram_used"),
            game_rss: positive("process_rss", 65_536.0),
            swap_used: memory("swap_used"),
            gpu: positive("gpu_vram_used", 65_536.0).map(GpuMemory::Used),
            ..Memory::default()
        },
    }
}

fn bounded(value: &str, min: f32, max: f32) -> Option<f32> {
    let value = value.parse::<f32>().ok()?;
    (min..=max).contains(&value).then_some(value)
}

#[derive(Clone, Copy)]
struct CpuTime {
    total: u64,
    idle: u64,
}

impl CpuTime {
    fn parse(contents: &str) -> Option<Self> {
        let mut fields = contents.lines().next()?.split_whitespace();
        if fields.next()? != "cpu" {
            return None;
        }
        let mut total = 0u64;
        let mut idle = 0u64;
        for (index, value) in fields.take(8).enumerate() {
            let ticks = value.parse::<u64>().ok()?;
            total = total.checked_add(ticks)?;
            if index == 3 || index == 4 {
                idle = idle.checked_add(ticks)?;
            }
        }
        (total > 0).then_some(Self { total, idle })
    }

    fn usage(self, previous: Self) -> Option<f32> {
        let total = self.total.checked_sub(previous.total)?;
        let idle = self.idle.checked_sub(previous.idle)?;
        (total > 0 && idle <= total).then(|| (total - idle) as f32 * 100.0 / total as f32)
    }
}

impl Memory {
    fn read_system(&mut self, contents: &str) {
        let field = |key| {
            contents.lines().find_map(|line| {
                let value = line.strip_prefix(key)?;
                value.split_whitespace().next()?.parse::<u64>().ok()
            })
        };
        let gib = |kib| kib as f32 / 1_048_576.0;
        let used = |total: Option<u64>, free| total?.checked_sub(field(free)?).map(gib);
        let total = field("MemTotal:").filter(|&kib| kib > 0);
        self.ram_total = total.map(gib);
        self.ram_used = used(total, "MemAvailable:").or(self.ram_used);
        let swap = field("SwapTotal:");
        self.swap_total = swap.map(gib);
        self.swap_used = used(swap, "SwapFree:").or(self.swap_used);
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
        if let Some(adreno) = fs::read_dir("/sys/class/devfreq")
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .find(|entry| {
                fs::read_link(entry.path().join("device/driver"))
                    .is_ok_and(|driver| driver.ends_with("adreno"))
            })
        {
            return Self {
                clock_hz: Some(adreno.path().join("cur_freq")),
                shared_memory: true,
                ..Self::default()
            };
        }
        let busy = fs::read_dir("/sys/class/drm")
            .ok()
            .into_iter()
            .flatten()
            .flatten()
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
        let value = fs::read_to_string(self.clock_hz.as_ref()?).ok()?;
        let hz = bounded(value.trim(), 1.0, 20_000_000_000.0)?;
        Some(hz / 1_000_000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn from_csv(csv: &str) -> Option<(Device, Option<Pacing>)> {
        let now = Instant::now();
        read_log(Cursor::new(csv), csv.len() as u64, now, now, now - WINDOW)
    }

    #[test]
    fn reads_only_complete_rows_and_interprets_named_columns() {
        let csv = "v1\nos,cpu,gpu,ram\nLinux,Example,Example,16\n\
            gpu_load,frametime,fps,ram_used,cpu_load,gpu_power,cpu_mhz,process_rss,elapsed\n\
            78,16.7,60,5.8,31,4.2,2400,2.4,200000000\n\
            82,23.1,59,6.1,35,4.5,2500,2.5,400000000";
        let (device, pacing) = from_csv(csv).unwrap();
        let pacing = pacing.unwrap();
        assert_eq!(pacing.fps, Some(60.0));
        assert_eq!(pacing.frame_ms, Some(16.7));
        assert_eq!(device.gpu.watts, Some(4.2));
        assert_eq!(device.cpu.mhz, Some(2400.0));
        assert_eq!(device.memory.game_rss, Some(2.4));
    }

    #[test]
    fn preserves_log_spacing_and_discards_history_before_game_binding() {
        let csv = "fps,frametime,elapsed\n55,18,0\n57,17.5,3000000000\n60,16.7,4000000000\n";
        let now = Instant::now();
        let (_, pacing) = read_log(
            Cursor::new(csv),
            csv.len() as u64,
            now,
            now,
            now - Duration::from_secs(2),
        )
        .unwrap();
        let pacing = pacing.unwrap();
        assert_eq!(pacing.history.len(), 2);
        assert_eq!(
            now.duration_since(pacing.history[0].at),
            Duration::from_secs(1)
        );
    }

    #[test]
    fn invalid_frames_and_sensors_are_missing_and_measured_zero_swap_is_valid() {
        let (device, pacing) =
            from_csv("fps,frametime,gpu_load,cpu_power,swap_used\nNaN,0,0,0,0\n").unwrap();
        assert!(pacing.is_none());
        assert_eq!(device.gpu.load, None);
        assert_eq!(device.cpu.watts, None);
        assert_eq!(device.memory.swap_used, Some(0.0));
    }

    #[test]
    fn reads_system_usage_from_linux_counters() {
        let old = CpuTime::parse("cpu 50 0 50 200 0 0 0 0 0 0\n").unwrap();
        let new = CpuTime::parse("cpu 55 0 55 230 10 0 0 0 1 0\n").unwrap();
        assert_eq!(new.usage(old), Some(20.0));
        assert_eq!(new.usage(new), None);
        let mut memory = Memory::default();
        memory.read_system(
            "MemTotal: 8388608 kB\nMemAvailable: 3145728 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB",
        );
        assert_eq!(memory.ram_used, Some(5.0));
        assert_eq!(memory.ram_total, Some(8.0));
        assert_eq!(memory.swap_used, Some(0.0));
    }
}
