use super::{Metrics, Sample, WINDOW};
use std::cell::OnceCell;
use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const LOG_TIMEOUT: Duration = Duration::from_secs(3);
const HEADER_LIMIT: u64 = 4 * 1024;
const TAIL_LIMIT: u64 = 32 * 1024;
const KGSL_BUSY: &str = "/sys/class/kgsl/kgsl-3d0/gpu_busy_percentage";

pub(super) struct Telemetry {
    log_dir: Option<PathBuf>,
    cpu: Option<CpuTime>,
    gpu_path: OnceCell<Option<PathBuf>>,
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
            gpu_path: OnceCell::new(),
        }
    }
}

impl Telemetry {
    pub(super) fn reset(&mut self) {
        self.cpu = None;
    }

    pub(super) fn read(&mut self, now: Instant) -> (Sample, Option<VecDeque<Sample>>) {
        let log = self.log_dir.as_deref().and_then(|dir| latest_log(dir, now));
        let logged = log
            .as_ref()
            .and_then(|samples| samples.back())
            .map_or_else(Metrics::default, |sample| sample.metrics);

        let next = fs::read_to_string("/proc/stat")
            .ok()
            .and_then(|contents| CpuTime::parse(&contents));
        let cpu = self.cpu.zip(next).and_then(|(old, new)| new.usage(old));
        self.cpu = next;
        let gpu = logged.gpu.or_else(|| {
            let path = self.gpu_path.get_or_init(find_gpu).as_ref()?;
            let busy = fs::read_to_string(path).ok()?;
            percent(busy.trim().trim_end_matches('%').trim_end())
        });
        let ram_gib = logged.ram_gib.or_else(|| {
            let contents = fs::read_to_string("/proc/meminfo").ok()?;
            used_memory(&contents)
        });
        let metrics = Metrics {
            cpu: logged.cpu.or(cpu),
            gpu,
            ram_gib,
            ..logged
        };
        (Sample { at: now, metrics }, log)
    }
}

fn latest_log(dir: &Path, now: Instant) -> Option<VecDeque<Sample>> {
    let (modified, path) = fs::read_dir(dir)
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
            (metadata.is_file() && modified.elapsed().ok()? <= LOG_TIMEOUT)
                .then(|| (modified, entry.path()))
        })
        .max()?;
    let file = File::open(&path).ok()?;
    let len = file.metadata().ok()?.len();
    let age = modified.elapsed().ok()?;
    read_log(file, len, now.checked_sub(age)?)
}

fn read_log(mut file: impl Read + Seek, len: u64, latest_at: Instant) -> Option<VecDeque<Sample>> {
    let mut head = Vec::new();
    (&mut file).take(HEADER_LIMIT).read_to_end(&mut head).ok()?;
    let head = String::from_utf8_lossy(&head);
    let columns = head
        .lines()
        .find(|line| {
            let columns = line.trim_end();
            ["fps", "frametime"]
                .iter()
                .all(|name| columns.split(',').any(|field| field == *name))
        })?
        .trim_end();

    let offset = len.saturating_sub(TAIL_LIMIT);
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut tail = Vec::new();
    file.take(len - offset).read_to_end(&mut tail).ok()?;
    let tail = String::from_utf8_lossy(&tail);
    let (lines, _) = tail.rsplit_once('\n')?;
    let lines = if offset == 0 {
        lines
    } else {
        lines.split_once('\n')?.1
    };
    let mut rows = lines.lines().rev();
    let (latest, elapsed) = parse_row(columns, rows.next()?)?;
    let mut samples = VecDeque::from([Sample {
        at: latest_at,
        metrics: latest,
    }]);
    if let Some(mut newer) = elapsed {
        let window_start = newer.saturating_sub(WINDOW.as_nanos() as u64);
        let latest_elapsed = newer;
        for row in rows {
            let Some((metrics, Some(elapsed))) = parse_row(columns, row) else {
                break;
            };
            if elapsed >= newer || elapsed < window_start || samples.len() >= 256 {
                break;
            }
            let Some(at) = latest_at.checked_sub(Duration::from_nanos(latest_elapsed - elapsed))
            else {
                break;
            };
            samples.push_front(Sample { at, metrics });
            newer = elapsed;
        }
    }
    Some(samples)
}

fn parse_row(columns: &str, row: &str) -> Option<(Metrics, Option<u64>)> {
    let field = |key| {
        columns
            .split(',')
            .zip(row.split(','))
            .find_map(|(name, value)| (name == key).then_some(value.trim()))
    };
    let metrics = Metrics {
        fps: bounded(field("fps")?, 0.0, 10_000.0).filter(|&fps| fps > 0.0),
        frame_ms: bounded(field("frametime")?, 0.0, 5_000.0).filter(|&ms| ms > 0.0),
        cpu: field("cpu_load").and_then(percent),
        gpu: field("gpu_load").and_then(percent),
        ram_gib: field("ram_used").and_then(|value| bounded(value, 0.0, 65_536.0)),
    };
    (metrics.fps.is_some() || metrics.frame_ms.is_some()).then(|| {
        (
            metrics,
            field("elapsed").and_then(|value| value.parse::<u64>().ok()),
        )
    })
}

fn percent(value: &str) -> Option<f32> {
    bounded(value, 0.0, 100.0)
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

fn used_memory(contents: &str) -> Option<f32> {
    let field = |key| {
        contents.lines().find_map(|line| {
            let value = line.strip_prefix(key)?;
            value.split_whitespace().next()?.parse::<u64>().ok()
        })
    };
    let used = field("MemTotal:")?.checked_sub(field("MemAvailable:")?)?;
    Some(used as f32 / 1_048_576.0)
}

fn find_gpu() -> Option<PathBuf> {
    let kgsl = Path::new(KGSL_BUSY);
    if kgsl.exists() {
        return Some(kgsl.to_owned());
    }
    fs::read_dir("/sys/class/drm")
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let number = name.to_str()?.strip_prefix("card")?.parse::<u32>().ok()?;
            let path = entry.path().join("device/gpu_busy_percent");
            path.exists().then_some((number, path))
        })
        .min()
        .map(|(_, path)| path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn from_csv(csv: &str) -> Option<Metrics> {
        read_log(
            Cursor::new(csv.as_bytes()),
            csv.len() as u64,
            Instant::now(),
        )?
        .back()
        .map(|sample| sample.metrics)
    }

    #[test]
    fn reads_latest_complete_row_by_column_name() {
        let csv = "v1\n0.8.4\nos,cpu,gpu,ram\nLinux,Example,Example,16\n\
            gpu_load,frametime,fps,ram_used,cpu_load,elapsed\n\
            78,16.7,60,5.8,31,200000000\n\
            82,17.2,58,5.9,35,400000000\n\
            91,23.1,43,6.1";
        let frame = from_csv(csv).unwrap();
        assert_eq!(frame.fps, Some(58.0));
        assert_eq!(frame.frame_ms, Some(17.2));
        assert_eq!(frame.gpu, Some(82.0));
        assert_eq!(frame.cpu, Some(35.0));
        assert_eq!(frame.ram_gib, Some(5.9));
    }

    #[test]
    fn reads_frame_data_at_the_end_of_large_logs() {
        let csv = format!("fps,frametime\n{}55,18.2\n", "60,16.7\n".repeat(8000));
        let frame = from_csv(&csv).unwrap();
        assert_eq!(frame.fps, Some(55.0));
        assert_eq!(frame.frame_ms, Some(18.2));
    }

    #[test]
    fn preserves_frame_spacing_and_drops_samples_outside_the_window() {
        let csv = "fps,frametime,elapsed\n55,18,0\n57,17.5,3000000000\n60,16.7,14000000000\n";
        let now = Instant::now();
        let samples = read_log(Cursor::new(csv), csv.len() as u64, now).unwrap();
        assert_eq!(samples.len(), 2);
        assert_eq!(samples[0].metrics.fps, Some(57.0));
        assert_eq!(now.duration_since(samples[0].at), Duration::from_secs(11));
        assert_eq!(samples[1].at, now);
    }

    #[test]
    fn ignores_invalid_frame_data_and_invalid_hardware_values() {
        assert!(from_csv("fps,frametime\n0,NaN\n").is_none());
        assert!(from_csv("fps,frametime\n").is_none());
        let frame = from_csv("fps,frametime,gpu_load\n60,16.7,-1\n").unwrap();
        assert_eq!(frame.gpu, None);
        assert_eq!(frame.cpu, None);
    }

    #[test]
    fn reads_system_usage_from_linux_counters() {
        let old = CpuTime::parse("cpu 50 0 50 200 0 0 0 0 0 0\n").unwrap();
        let new = CpuTime::parse("cpu 55 0 55 230 10 0 0 0 1 0\n").unwrap();
        assert_eq!(new.usage(old), Some(20.0));
        assert_eq!(new.usage(new), None);
        assert_eq!(
            used_memory("MemTotal: 8388608 kB\nMemAvailable: 3145728 kB"),
            Some(5.0)
        );
        assert_eq!(used_memory("MemTotal: 8388608 kB\n"), None);
    }
}
