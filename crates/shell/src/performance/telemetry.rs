use super::sensors::Sensors;
use super::{Game, WINDOW};
use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const LOG_TIMEOUT: Duration = Duration::from_secs(3);
const RELAY_FPS_WINDOW: Duration = Duration::from_secs(1);
const HEADER_LIMIT: u64 = 4 * 1024;
const TAIL_LIMIT: u64 = 256 * 1024;
const CPU_WINDOW: Duration = Duration::from_secs(2);
const CPU_WARMUP: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Default)]
pub(super) struct Processor {
    pub load: Option<f32>,
    pub mhz: Option<f32>,
    pub temp_c: Option<f32>,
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
    pub cores: [Option<Core>; 8],
    pub traffic: Option<Traffic>,
    pub gpu: Processor,
    pub memory: Memory,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Core {
    pub load: Option<f32>,
    pub mhz: Option<f32>,
}

#[derive(Clone, Copy)]
pub(super) struct Traffic {
    pub down: f32,
    pub up: f32,
}

pub(super) struct FrameSample {
    pub at: Instant,
    pub ms: Option<f32>,
}

pub(super) struct Pacing {
    pub fps: Option<f32>,
    pub frame_ms: Option<f32>,
    pub refresh_hz: Option<u16>,
    pub upscaler: Option<&'static str>,
    pub history: Vec<FrameSample>,
}

#[derive(Default)]
struct SampleStamp {
    end: u64,
    row: String,
    at: Option<Instant>,
}

enum Source<'a> {
    MangoHud(&'a mut SampleStamp),
    Gamescope,
}

pub(super) struct Telemetry {
    log_dir: Option<PathBuf>,
    samples: std::collections::HashMap<PathBuf, SampleStamp>,
    relay_dir: Option<PathBuf>,
    cpu: CpuWindow,
    cores: [CpuWindow; 8],
    network: Network,
    sensors: Option<Sensors>,
}

impl Default for Telemetry {
    fn default() -> Self {
        Self {
            samples: Default::default(),
            log_dir: configured_dir("ARMADA_VIEW_MANGOHUD_LOG_DIR").or_else(|| {
                let home = std::env::var_os("HOME")?;
                Some(PathBuf::from(home).join(".local/share/armada-view/mangohud"))
            }),
            relay_dir: configured_dir("ARMADA_VIEW_FRAME_RELAY_DIR").or_else(|| {
                configured_dir("XDG_RUNTIME_DIR").map(|runtime| runtime.join("armada-view-frames"))
            }),
            cpu: CpuWindow::default(),
            cores: Default::default(),
            network: Default::default(),
            sensors: None,
        }
    }
}

fn configured_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

impl Telemetry {
    pub(super) fn reset(&mut self) {
        self.cpu = CpuWindow::default();
        self.cores = Default::default();
        self.network = Network::default();
    }

    pub(super) fn read(&mut self, now: Instant, game: Option<Game>) -> (Device, Option<Pacing>) {
        let (mut device, csv) = self
            .log_dir
            .as_deref()
            .zip(game)
            .and_then(|(dir, game)| latest_log(dir, now, game, &mut self.samples))
            .unwrap_or_default();
        let pacing = self
            .relay_dir
            .as_deref()
            .zip(game)
            .and_then(|(dir, game)| read_relay(dir, now, game))
            .map(|(pacing, rss)| {
                device.memory.game_rss = rss.or(device.memory.game_rss);
                pacing
            })
            .or(csv);

        let stat = fs::read_to_string("/proc/stat").unwrap_or_default();
        let next = CpuTime::parse(&stat);
        let cpu_load = self.cpu.sample(now, next);
        if next.is_some() {
            device.cpu.load = cpu_load;
        }
        for line in stat.lines() {
            let Some((index, ticks)) = line.strip_prefix("cpu").and_then(|s| s.split_once(' '))
            else {
                continue;
            };
            let Ok(i) = index.parse::<usize>() else {
                continue;
            };
            if let Some(core) = self.cores.get_mut(i) {
                device.cores[i] = Some(Core {
                    load: core.sample(now, CpuTime::ticks(ticks.split_whitespace())),
                    mhz: None,
                });
            }
        }
        device.traffic = self.network.read(now);

        self.sensors
            .get_or_insert_with(Sensors::discover)
            .apply(now, &mut device);
        if let Ok(contents) = fs::read_to_string("/proc/meminfo") {
            device.memory.read_system(&contents);
        }
        (device, pacing)
    }
}

fn latest_log(
    root: &Path,
    now: Instant,
    game: Game,
    samples: &mut std::collections::HashMap<PathBuf, SampleStamp>,
) -> Option<(Device, Option<Pacing>)> {
    let mut logs: Vec<_> = fs::read_dir(root.join(game.id.to_string()))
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
        .collect();
    samples.retain(|path, _| logs.iter().any(|(_, candidate)| candidate == path));
    logs.sort_unstable_by(|a, b| b.cmp(a));
    let mut fallback = None;
    for (_, path) in logs {
        let stamp = samples.entry(path.clone()).or_default();
        if let Some(reading) = read_current_log(&path, now, game, Source::MangoHud(stamp)) {
            if reading.1.is_some() {
                return Some(reading);
            }
            fallback.get_or_insert(reading);
        }
    }
    fallback
}

// The optional host publisher atomically replaces a regular file, with the same
// fps,frametime,elapsed columns as MangoHud. FPS may be blank. Frame time is an
// app-frame interval in ms, and elapsed is monotonic ns within this capture.
// Publish only new samples: the file mtime dates the last row.
fn read_relay(root: &Path, now: Instant, game: Game) -> Option<(Pacing, Option<f32>)> {
    let path = root.join(game.id.to_string()).join("gamescope.csv");
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let (device, pacing) = read_current_log(&path, now, game, Source::Gamescope)?;
    let mut pacing = pacing?;
    let first = pacing.history.first()?;
    if first
        .ms
        .is_some_and(|ms| ms > first.at.duration_since(game.since).as_secs_f32() * 1_000.0)
    {
        pacing.history.remove(0);
    }
    let frames = consecutive(&pacing.history);
    frames.last()?.ms?;
    pacing.fps = pacing.fps.or_else(|| relay_fps(frames));
    Some((pacing, device.memory.game_rss))
}

fn consecutive(history: &[FrameSample]) -> &[FrameSample] {
    let gap = history.windows(2).rposition(|pair| {
        let (older, newer) = (&pair[0], &pair[1]);
        let Some(ms) = newer.ms else { return true };
        let receive_ms = newer.at.duration_since(older.at).as_secs_f32() * 1_000.0;
        older.ms.is_none() || (receive_ms - ms).abs() > (ms * 0.5).max(2.0)
    });
    &history[gap.map_or(0, |i| i + 1)..]
}

fn relay_fps(history: &[FrameSample]) -> Option<f32> {
    let latest = history.last()?.at;
    let mut count = 0;
    let mut total_ms = 0.0;
    for pair in history.windows(2).rev() {
        let (older, newer) = (&pair[0], &pair[1]);
        if latest.duration_since(older.at) > RELAY_FPS_WINDOW {
            break;
        }
        count += 1;
        total_ms += newer.ms?;
    }
    if count < 2 {
        return None;
    }
    let fps = count as f32 * 1_000.0 / total_ms;
    (fps <= 10_000.0).then_some(fps)
}

fn read_current_log(
    path: &Path,
    now: Instant,
    game: Game,
    source: Source<'_>,
) -> Option<(Device, Option<Pacing>)> {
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
        source,
    )
}

fn read_log(
    mut file: impl Read + Seek,
    len: u64,
    now: Instant,
    latest_at: Instant,
    start: Instant,
    mut source: Source<'_>,
) -> Option<(Device, Option<Pacing>)> {
    let mut head = Vec::new();
    (&mut file)
        .take(HEADER_LIMIT.min(len))
        .read_to_end(&mut head)
        .ok()?;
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
    let (lines, partial) = tail.rsplit_once('\n')?;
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
    let latest_at = match &mut source {
        Source::MangoHud(stamp) => {
            let end = len - partial.len() as u64;
            if stamp.end != end || stamp.row != latest {
                stamp.end = end;
                stamp.row = latest.to_owned();
                stamp.at = Some(latest_at);
            }
            let at = stamp.at?;
            if now.saturating_duration_since(at) > LOG_TIMEOUT || at < start {
                return None;
            }
            at
        }
        Source::Gamescope => latest_at,
    };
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
            fps,
            frame_ms,
            refresh_hz: value("display_refresh")
                .and_then(|s| s.parse().ok())
                .filter(|hz| (1..=1000).contains(hz)),
            upscaler: match value("upscaler") {
                Some("0") => Some("OFF"),
                Some("1") => Some("Nearest"),
                Some("2") => Some("FSR"),
                Some("3") => Some("NIS"),
                Some("4") => Some("Pixel"),
                Some("5") => Some("SGSR"),
                _ => None,
            },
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
        },
        gpu: Processor {
            load: positive("gpu_load", 100.0),
            mhz: positive("gpu_core_clock", 20_000.0),
            temp_c: temp("gpu_temp"),
        },
        cores: Default::default(),
        traffic: None,
        memory: Memory {
            ram_used: memory("ram_used"),
            game_rss: positive("process_rss", 65_536.0),
            swap_used: memory("swap_used"),
            gpu: positive("gpu_vram_used", 65_536.0).map(GpuMemory::Used),
            ..Memory::default()
        },
    }
}

pub(super) fn bounded(value: &str, min: f32, max: f32) -> Option<f32> {
    let value = value.parse::<f32>().ok()?;
    (min..=max).contains(&value).then_some(value)
}

#[derive(Default)]
struct Network {
    previous: Option<(Instant, u64, u64)>,
    rate: Option<Traffic>,
}

impl Network {
    fn read(&mut self, now: Instant) -> Option<Traffic> {
        if self
            .previous
            .is_some_and(|(then, ..)| now.saturating_duration_since(then) < Duration::from_secs(1))
        {
            return self.rate;
        }
        let counters = fs::read_to_string("/proc/net/dev").ok()?;
        self.rate = self.sample(now, &counters);
        self.rate
    }

    fn sample(&mut self, now: Instant, input: &str) -> Option<Traffic> {
        let (rx, tx) = input
            .lines()
            .filter_map(|line| {
                let (name, bytes) = line.split_once(':')?;
                if name.trim() == "lo" {
                    return None;
                }
                let mut fields = bytes.split_whitespace();
                Some((
                    fields.next()?.parse::<u64>().ok()?,
                    fields.nth(7)?.parse::<u64>().ok()?,
                ))
            })
            .reduce(|(rx, tx), (a, b)| (rx.saturating_add(a), tx.saturating_add(b)))?;
        let (then, old_rx, old_tx) = self.previous.replace((now, rx, tx))?;
        let seconds = now.saturating_duration_since(then).as_secs_f32();
        if seconds == 0.0 || seconds > 3.0 {
            return None;
        }
        Some(Traffic {
            down: rx.checked_sub(old_rx)? as f32 / seconds / 1000.0,
            up: tx.checked_sub(old_tx)? as f32 / seconds / 1000.0,
        })
    }
}

#[derive(Default)]
struct CpuWindow(VecDeque<(Instant, CpuTime)>);

impl CpuWindow {
    fn sample(&mut self, now: Instant, next: Option<CpuTime>) -> Option<f32> {
        let samples = &mut self.0;
        let Some(next) = next else {
            samples.clear();
            return None;
        };
        if samples.back().is_some_and(|&(at, prev)| {
            now.saturating_duration_since(at) >= CPU_WINDOW || next.delta(prev).is_none()
        }) {
            samples.clear();
        }
        samples.push_back((now, next));
        while samples
            .get(1)
            .is_some_and(|&(at, _)| now.saturating_duration_since(at) >= CPU_WINDOW)
        {
            samples.pop_front();
        }
        let &(at, old) = samples.front()?;
        if now.saturating_duration_since(at) < CPU_WARMUP {
            return None;
        }
        let (busy, total) = next.delta(old)?;
        (total > 0).then(|| busy as f32 * 100.0 / total as f32)
    }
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
        Self::ticks(fields)
    }

    fn ticks<'a>(fields: impl Iterator<Item = &'a str>) -> Option<Self> {
        let mut total = 0u64;
        let mut idle = 0u64;
        let mut count = 0;
        for (index, value) in fields.take(8).enumerate() {
            let ticks = value.parse::<u64>().ok()?;
            total = total.checked_add(ticks)?;
            if index == 3 || index == 4 {
                idle = idle.checked_add(ticks)?;
            }
            count += 1;
        }
        (count >= 4 && total > 0).then_some(Self { total, idle })
    }

    fn delta(self, previous: Self) -> Option<(u64, u64)> {
        let total = self.total.checked_sub(previous.total)?;
        let idle = self.idle.checked_sub(previous.idle)?;
        Some((total.checked_sub(idle)?, total))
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn from_csv(csv: &str) -> Option<(Device, Option<Pacing>)> {
        let now = Instant::now();
        read_log(
            Cursor::new(csv),
            csv.len() as u64,
            now,
            now,
            now - WINDOW,
            Source::MangoHud(&mut SampleStamp::default()),
        )
    }

    #[test]
    fn incomplete_writes_do_not_refresh_expired_frames() {
        let mut stamp = SampleStamp::default();
        let now = Instant::now();
        let mut read = |csv: &str, at| {
            read_log(
                Cursor::new(csv),
                csv.len() as u64,
                at,
                at,
                now - WINDOW,
                Source::MangoHud(&mut stamp),
            )
        };
        assert!(read("fps,frametime\n60,16\n", now).is_some());
        let later = now + LOG_TIMEOUT + Duration::from_secs(1);
        assert!(read("fps,frametime\n60,16\n6", later).is_none());
        assert!(read("fps,frametime\n60,16\n60,16\n", later).is_some());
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
            Source::MangoHud(&mut SampleStamp::default()),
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
        assert_eq!(device.memory.swap_used, Some(0.0));
    }

    #[test]
    fn fresh_relay_smooths_app_frames_and_stale_relay_falls_back() {
        let root =
            std::env::temp_dir().join(format!("armada-view-relay-test-{}", std::process::id()));
        let relay_dir = root.join("relay");
        let log_dir = root.join("mangohud");
        let game = Game {
            id: 123,
            since: Instant::now() - Duration::from_secs(1),
        };
        let relay = relay_dir.join("123/gamescope.csv");
        let log = log_dir.join("123/native.csv");
        fs::create_dir_all(relay.parent().unwrap()).unwrap();
        fs::create_dir_all(log.parent().unwrap()).unwrap();
        fs::write(
            &relay,
            "fps,frametime,elapsed,process_rss\n,16.667,10000000,\n,10,21000000,\n,30,50000000,\n,10,60000000,0.125\n",
        )
        .unwrap();
        fs::write(&log, "fps,frametime,elapsed\n60,16.667,10000000\n").unwrap();
        let mut telemetry = Telemetry {
            samples: Default::default(),
            log_dir: Some(log_dir),
            relay_dir: Some(relay_dir),
            cpu: CpuWindow::default(),
            cores: Default::default(),
            network: Default::default(),
            sensors: None,
        };
        let (device, frame) = telemetry.read(Instant::now(), Some(game));
        assert_eq!(device.memory.game_rss, Some(0.125));
        let frame = frame.unwrap();
        assert_eq!(frame.fps, Some(60.0));
        assert_eq!(frame.frame_ms, Some(10.0));
        assert_eq!(frame.history.len(), 4);
        assert_eq!(
            frame.history[3].at - frame.history[0].at,
            Duration::from_millis(50)
        );

        File::open(&relay)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - LOG_TIMEOUT - Duration::from_secs(1))
            .unwrap();
        let (device, fallback) = telemetry.read(Instant::now(), Some(game));
        assert_eq!(device.memory.game_rss, None);
        let fallback = fallback.unwrap();
        assert_eq!(fallback.fps, Some(60.0));
        assert_eq!(fallback.frame_ms, Some(16.667));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn wake_excludes_the_frame_that_spanned_sleep_but_keeps_game_stalls() {
        use crate::performance::{Overlay, Performance};

        let root = std::env::temp_dir().join(format!("armada-view-wake-{}", std::process::id()));
        let path = root.join("620/gamescope.csv");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            "fps,frametime,elapsed\n,16,16000000\n,2400,2416000000\n,16,2432000000\n,250,2682000000\n",
        )
        .unwrap();
        let now = Instant::now();
        let mut panel = Performance::default();
        panel.set_game(Some(620));
        panel.select(Overlay::System);
        panel.poll(now - Duration::from_secs(2), false);
        panel.resume(now - Duration::from_millis(500));
        assert_eq!(panel.overlay, Overlay::System);
        let (frame, _) = read_relay(&root, now, panel.game.unwrap()).unwrap();
        assert_eq!(frame.history.len(), 2);
        assert_eq!(frame.history[1].ms, Some(250.0));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn display_metadata_follows_the_latest_frame_and_accepts_older_exporters() {
        let sample = |row: &str| from_csv(row).unwrap().1.unwrap();
        let frame = sample("fps,frametime,display_refresh,upscaler\n60,16.7,60,2\n60,16.7,120,5\n");
        assert_eq!(frame.refresh_hz, Some(120));
        assert_eq!(frame.upscaler, Some("SGSR"));
        for frame in [
            sample("fps,frametime\n60,16.7\n"),
            sample("fps,frametime,display_refresh,upscaler\n60,16.7,0,-1\n"),
        ] {
            assert_eq!(frame.refresh_hz, None);
            assert_eq!(frame.upscaler, None);
        }
    }

    #[test]
    fn traffic_ignores_loopback_and_discards_counter_resets() {
        let mut network = Network::default();
        let now = Instant::now();
        assert!(network
            .sample(now, "wlan0: 1000 0 0 0 0 0 0 0 10")
            .is_none());
        let reading = network
            .sample(
                now + Duration::from_secs(2),
                "lo: 99999 0 0 0 0 0 0 0 99\nwlan0: 29000 0 0 0 0 0 0 0 2010",
            )
            .unwrap();
        assert_eq!(reading.down, 14.0);
        assert_eq!(reading.up, 1.0);
        assert!(network
            .sample(now + Duration::from_secs(3), "wlan0: 1 0 0 0 0 0 0 0 2")
            .is_none());
    }

    #[test]
    fn relay_fps_uses_only_a_recent_run_of_consecutive_valid_intervals() {
        let rate = |samples: &[FrameSample]| relay_fps(consecutive(samples));
        let start = Instant::now();
        let frame = |at, ms| FrameSample {
            at: start + Duration::from_millis(at),
            ms,
        };
        let frames = [
            frame(0, Some(20.0)),
            frame(20, Some(20.0)),
            frame(200, Some(20.0)),
            frame(250, Some(50.0)),
            frame(300, Some(50.0)),
        ];
        assert_eq!(rate(&frames[..4]), None);
        assert_eq!(rate(&frames), Some(20.0));
        assert_eq!(rate(&[frame(250, None), frame(300, Some(50.0))]), None);
        assert_eq!(
            rate(&[
                frame(0, Some(800.0)),
                frame(800, Some(800.0)),
                frame(1600, Some(800.0))
            ]),
            None
        );
    }

    #[test]
    fn cpu_load_uses_total_ticks_over_the_window_not_an_average_of_polls() {
        let start = Instant::now();
        let mut cpu = CpuWindow::default();
        let mut sample =
            |ms, stat| cpu.sample(start + Duration::from_millis(ms), CpuTime::parse(stat));
        assert_eq!(sample(0, "cpu 50 0 50 200 0 0 0 0 0 0"), None);
        assert_eq!(sample(250, "cpu 90 0 50 200 0 0 0 0 0 0"), None);
        assert_eq!(sample(2000, "cpu 90 0 50 350 10 0 0 0 1 0"), Some(20.0));
        assert_eq!(sample(2250, "cpu 90 0 50 375 10 0 0 0 1 0"), Some(0.0));
    }

    #[test]
    fn cpu_load_starts_a_new_window_after_a_counter_reset_or_poll_gap() {
        let start = Instant::now();
        let mut cpu = CpuWindow::default();
        let mut sample =
            |ms, stat| cpu.sample(start + Duration::from_millis(ms), CpuTime::parse(stat));
        assert_eq!(sample(0, "cpu 40 0 0 100"), None);
        assert_eq!(sample(1000, "cpu 65 0 0 175"), Some(25.0));
        assert_eq!(sample(1100, "cpu 10 0 0 20"), None);
        assert_eq!(sample(2100, "cpu 20 0 0 60"), Some(20.0));
        assert_eq!(sample(5000, "cpu 40 0 0 90"), None);
    }

    #[test]
    fn reads_system_memory_including_zero_swap() {
        let mut memory = Memory::default();
        memory.read_system(
            "MemTotal: 8388608 kB\nMemAvailable: 3145728 kB\nSwapTotal: 0 kB\nSwapFree: 0 kB",
        );
        assert_eq!(memory.ram_used, Some(5.0));
        assert_eq!(memory.ram_total, Some(8.0));
        assert_eq!(memory.swap_used, Some(0.0));
    }
}
