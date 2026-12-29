use armada_view_core::{parse_running_app, AppId, GameName, Selection};
use serde::Deserialize;
use std::fs;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::time::{Duration, Instant};

pub fn library_dirs(root: &Path) -> Vec<std::path::PathBuf> {
    let mut dirs = vec![root.join("steamapps")];
    if let Ok(text) = fs::read_to_string(dirs[0].join("libraryfolders.vdf"))
        .or_else(|_| fs::read_to_string(root.join("config/libraryfolders.vdf")))
    {
        for path in armada_view_core::parse_library_paths(&text) {
            let path = Path::new(&path);
            if path.is_absolute() {
                let dir = path.join("steamapps");
                if !dirs.contains(&dir) {
                    dirs.push(dir);
                }
            }
        }
    }
    dirs
}

#[derive(Default, Debug)]
pub struct Tracker {
    offset: u64,
    anchor: Vec<u8>,
    tracked: std::collections::HashMap<u32, (AppId, u64)>,
    starts: std::collections::HashMap<u32, u64>,
    registry: Option<(Instant, Selection)>,
}

impl Tracker {
    pub fn running_app(
        &mut self,
        root: &Path,
        registry: &Path,
        proc_root: Option<&Path>,
    ) -> Selection {
        if cfg!(target_os = "linux") && !crate::inside_flatpak() {
            if let Ok(file) = fs::File::open(root.join("logs/gameprocess_log.txt")) {
                let proc_root = proc_root.unwrap_or_else(|| Path::new("/proc"));
                if let Ok(id) = self.read_events(file, |pid| process_start(proc_root, pid)) {
                    self.registry = None;
                    return selection(id);
                }
            }
        }
        match fs::read_to_string(registry)
            .ok()
            .and_then(|text| parse_running_app(&text).ok())
        {
            Some(value) => {
                self.registry = Some((Instant::now(), value.clone()));
                value
            }
            None => self
                .registry
                .as_ref()
                .filter(|(at, _)| at.elapsed() < Duration::from_secs(1))
                .map_or(Selection::None, |(_, value)| value.clone()),
        }
    }

    fn read_events(
        &mut self,
        mut file: impl Read + io::Seek,
        start: impl Fn(u32) -> Option<u64>,
    ) -> io::Result<Option<AppId>> {
        use io::{BufRead, SeekFrom};
        // Check the previous boundary before resuming a rotated or rewritten log.
        file.seek(SeekFrom::Start(self.offset - self.anchor.len() as u64))?;
        let mut boundary = vec![0; self.anchor.len()];
        if file.read_exact(&mut boundary).is_err() || boundary != self.anchor {
            file.rewind()?;
            self.offset = 0;
            self.anchor.clear();
            self.tracked.clear();
        }
        let mut reader = io::BufReader::new(file);
        let mut line = Vec::new();
        loop {
            line.clear();
            reader.read_until(b'\n', &mut line)?;
            if !line.ends_with(b"\n") {
                break;
            }
            self.offset += line.len() as u64;
            self.anchor.clear();
            self.anchor
                .extend_from_slice(&line[line.len().saturating_sub(128)..]);
            self.event(String::from_utf8_lossy(&line).trim_end());
        }
        self.tracked.retain(|&pid, _| {
            let Some(current) = start(pid) else {
                return false;
            };
            *self.starts.entry(pid).or_insert(current) == current
        });
        self.starts.retain(|pid, _| self.tracked.contains_key(pid));
        Ok(self
            .tracked
            .values()
            .max_by_key(|(_, order)| order)
            .map(|(id, _)| *id))
    }

    fn event(&mut self, line: &str) {
        let tracked = &mut self.tracked;
        let Some((_, message)) = line
            .strip_prefix('[')
            .and_then(|line| line.split_once("] "))
        else {
            return;
        };
        if message.starts_with("Client version: ") {
            tracked.clear();
            self.starts.clear();
        } else if let Some(removed) = message
            .strip_prefix("Remove ")
            .and_then(|message| message.strip_suffix(" from running list"))
            .and_then(app_id)
        {
            tracked.retain(|_, (id, _)| *id != removed);
            self.starts.retain(|pid, _| tracked.contains_key(pid));
        } else if let Some((id, action)) = message
            .strip_prefix("AppID ")
            .and_then(|message| message.split_once(' '))
            .and_then(|(raw, action)| Some((app_id(raw)?, action)))
        {
            if let Some(pid) = tracked_pid(action, "adding PID ", " as a tracked process") {
                tracked.insert(pid, (id, self.offset));
            } else if let Some(pid) = tracked_pid(action, "no longer tracking PID ", ", exit code ")
            {
                if tracked.get(&pid).is_some_and(|(app, _)| *app == id) {
                    tracked.remove(&pid);
                    self.starts.remove(&pid);
                }
            }
        }
    }
}

fn process_start(root: &Path, pid: u32) -> Option<u64> {
    let stat = fs::read_to_string(root.join(format!("{pid}/stat"))).ok()?;
    let mut fields = stat.rsplit_once(") ")?.1.split_whitespace();
    if matches!(fields.next()?, "Z" | "X" | "x") {
        return None;
    }
    // /proc stat field 22 is the start time in ticks since boot.
    match fields.nth(18) {
        Some(ticks) => ticks.parse().ok(),
        None if root != Path::new("/proc") => Some(0),
        None => None,
    }
}

#[cfg(test)]
fn running_in_log(log: &[u8], partial_start: bool, live: impl Fn(u32) -> bool) -> Option<AppId> {
    let log = if partial_start {
        &log[log.iter().position(|&b| b == b'\n')? + 1..]
    } else {
        log
    };
    Tracker::default()
        .read_events(io::Cursor::new(log), |pid| live(pid).then_some(1))
        .unwrap()
}

fn tracked_pid(action: &str, prefix: &str, suffix: &str) -> Option<u32> {
    let pid = action
        .strip_prefix(prefix)?
        .split_once(suffix)?
        .0
        .parse()
        .ok()?;
    (pid != 0).then_some(pid)
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Focus {
    appid: u32,
    #[serde(default)]
    name: String,
    #[serde(default)]
    pub account: u32,
}

impl Focus {
    pub fn selection(self) -> Selection {
        match AppId::new(self.appid) {
            Ok(id) => Selection::App {
                id,
                name: GameName::new(self.name.trim()).ok(),
            },
            Err(_) => Selection::None,
        }
    }
}

pub fn focus_changes() -> impl iced::futures::Stream<Item = Option<Focus>> {
    use iced::futures::SinkExt;

    iced::stream::channel(1, |mut output| async move {
        let path = std::env::var_os("ARMADA_VIEW_STEAM_FOCUS")
            .unwrap_or_else(|| "/run/armada/view/focus".into());
        let mut previous: Option<Focus> = None;
        loop {
            let focus = read_focus(Path::new(&path));
            let left_library = matches!((&focus, &previous), (Some(now), Some(last))
                if now.appid == 0 && now.account == last.account);
            if !left_library && focus != previous {
                if output.send(focus.clone()).await.is_err() {
                    return;
                }
                previous = focus;
            }
            let delay = if previous.is_some() { 40 } else { 200 };
            tokio::time::sleep(Duration::from_millis(delay)).await;
        }
    })
}

fn read_focus(path: &Path) -> Option<Focus> {
    let file = fs::File::open(path).ok()?;
    let metadata = file.metadata().ok()?;
    let age = metadata.modified().ok()?.elapsed().ok()?;
    if !metadata.is_file() || metadata.len() > 8192 || age >= Duration::from_secs(2) {
        return None;
    }
    serde_json::from_str(&io::read_to_string(file).ok()?).ok()
}

pub fn browsing_app(targets: Option<&Path>) -> Selection {
    selection(match targets {
        Some(path) => fs::read(path)
            .ok()
            .and_then(|data| browsing_in_targets(&data)),
        None => browser_route(),
    })
}

fn browser_route() -> Option<AppId> {
    const LIMIT: usize = 64 * 1024;
    let timeout = Duration::from_millis(150);
    let deadline = Instant::now() + timeout;
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, 8080));
    let mut stream = TcpStream::connect_timeout(&address, timeout).ok()?;
    stream.set_write_timeout(Some(time_left(deadline)?)).ok()?;
    stream
        .write_all(b"GET /json/list HTTP/1.1\r\nHost: 127.0.0.1:8080\r\nConnection: close\r\n\r\n")
        .ok()?;
    let mut data = Vec::new();
    let mut chunk = [0; 4096];
    let mut body_range: Option<std::ops::Range<usize>> = None;
    loop {
        stream.set_read_timeout(Some(time_left(deadline)?)).ok()?;
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 || data.len() + n > LIMIT {
            return None;
        }
        data.extend_from_slice(&chunk[..n]);
        if body_range.is_none() {
            if let Some(end) = data.windows(4).position(|bytes| bytes == b"\r\n\r\n") {
                let start = end + 4;
                let len = content_length(std::str::from_utf8(&data[..end]).ok()?)?;
                if len > LIMIT - start {
                    return None;
                }
                body_range = Some(start..start + len);
            }
        }
        if let Some(body) = body_range
            .as_ref()
            .and_then(|range| data.get(range.clone()))
        {
            return browsing_in_targets(body);
        }
    }
}

fn time_left(deadline: Instant) -> Option<Duration> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|time| !time.is_zero())
}

fn content_length(header: &str) -> Option<usize> {
    let mut lines = header.lines();
    if lines.next()?.split_whitespace().nth(1)? != "200" {
        return None;
    }
    lines.find_map(|line| {
        let (key, value) = line.split_once(':')?;
        if !key.eq_ignore_ascii_case("Content-Length") {
            return None;
        }
        value.trim().parse().ok()
    })
}

fn browsing_in_targets(targets: &[u8]) -> Option<AppId> {
    #[derive(Deserialize)]
    struct Target {
        title: String,
        url: String,
    }

    let targets: Vec<Target> = serde_json::from_slice(targets).ok()?;
    targets
        .iter()
        .filter(|target| target.title == "SharedJSContext")
        .find_map(|target| {
            let route = target
                .url
                .strip_prefix("https://steamloopback.host/routes/library/")?;
            let path = route.split(['?', '#']).next()?;
            let mut segments = path.split('/');
            match segments.next()? {
                "app" => app_id(segments.next()?),
                "collection" => {
                    segments
                        .next()
                        .filter(|collection| !collection.is_empty())?;
                    app_id(segments.next()?)
                }
                _ => None,
            }
        })
}

fn app_id(raw: &str) -> Option<AppId> {
    if !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    AppId::new(raw.parse().ok()?).ok()
}

fn selection(id: Option<AppId>) -> Selection {
    id.map_or(Selection::None, |id| Selection::App { id, name: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busy_logs_keep_live_processes_but_never_revive_reused_pids() {
        let mut tracker = Tracker::default();
        let mut log = "[now] AppID 620 adding PID 42 as a tracked process\n".to_owned();
        let mut poll = |text: &str, start| {
            tracker
                .read_events(io::Cursor::new(text), |_| Some(start))
                .unwrap()
                .map(AppId::get)
        };
        assert_eq!(poll(&log, 1), Some(620));
        log.push_str(&"unrelated event\n".repeat(10000));
        assert_eq!(poll(&log, 1), Some(620));
        assert_eq!(poll(&log, 2), None);
        assert_eq!(poll(&log, 2), None);
    }

    const LAUNCH: &str = "[2026-11-29 10:54:58] AppID 1145350 adding PID 14335 as a tracked process \"steam-launch-wrapper\"\r\n\
        [2026-11-29 10:55:04] AppID 1145350 adding PID 14649 as a tracked process\r\n\
        [2026-11-29 10:55:16] AppID 1145350 no longer tracking PID 14649, exit code -1\r\n";

    #[test]
    fn highlight_distinguishes_a_filter_from_an_unavailable_observer() {
        let parse_focus = |data| serde_json::from_str::<Focus>(data).ok();
        let highlight = |data| parse_focus(data).map(Focus::selection);
        assert_eq!(highlight(r#"{"appid":0}"#), Some(Selection::None));
        assert_eq!(
            highlight(r#"{"appid":4294967295,"name":" Game "}"#),
            Some(Selection::App {
                id: AppId::new(u32::MAX).unwrap(),
                name: GameName::new("Game").ok()
            })
        );
        assert_eq!(
            parse_focus(r#"{"appid":7,"account":77}"#),
            Some(Focus {
                appid: 7,
                name: String::new(),
                account: 77
            })
        );
        for value in [
            "",
            "null",
            "{}",
            r#"{"appid":-1}"#,
            r#"{"appid":4294967296}"#,
            r#"{"appid":7,"account":"../77"}"#,
        ] {
            assert_eq!(parse_focus(value), None);
        }
    }

    #[test]
    fn hades_is_running_until_steam_removes_it() {
        assert_eq!(
            running_in_log(LAUNCH.as_bytes(), false, |pid| pid == 14335).map(AppId::get),
            Some(1145350)
        );
        let exited = format!("{LAUNCH}[2026-11-29 10:55:16] Remove 1145350 from running list\r\n");
        assert_eq!(running_in_log(exited.as_bytes(), false, |_| true), None);
    }

    #[test]
    fn untracked_or_dead_pids_do_not_report_a_game() {
        assert_eq!(running_in_log(LAUNCH.as_bytes(), false, |_| false), None);
        assert_eq!(
            running_in_log(LAUNCH.as_bytes(), false, |pid| pid == 14649),
            None
        );
    }

    #[test]
    fn most_recent_live_tracking_wins_and_exit_restores_the_other_game() {
        let both = format!(
            "{LAUNCH}[2026-11-29 10:55:18] AppID 570 adding PID 14700 as a tracked process\n"
        );
        assert_eq!(
            running_in_log(both.as_bytes(), false, |_| true).map(AppId::get),
            Some(570)
        );
        let exited = format!("{both}[2026-11-29 10:55:19] Remove 570 from running list\n");
        assert_eq!(
            running_in_log(exited.as_bytes(), false, |_| true).map(AppId::get),
            Some(1145350)
        );
    }

    #[test]
    fn restarting_steam_discards_the_old_client_process_list() {
        let restarted = format!("{LAUNCH}[2026-11-29 10:56:00] Client version: 1793740892\n");
        assert_eq!(running_in_log(restarted.as_bytes(), false, |_| true), None);
    }

    #[test]
    fn truncated_tail_ignores_partial_first_and_last_records() {
        let partial = format!("{LAUNCH}[2026-11-29 10:55:16] Remove 1145350 from running list");
        assert_eq!(
            running_in_log(partial.as_bytes(), false, |_| true).map(AppId::get),
            Some(1145350)
        );
        assert_eq!(
            running_in_log(partial.as_bytes(), true, |pid| pid == 14335),
            None
        );
    }

    fn browsing(url: &str) -> Option<u32> {
        let targets = serde_json::json!([
            {"title": "Other", "url": "https://steamloopback.host/routes/library/app/570"},
            {"title": "SharedJSContext", "url": url}
        ]);
        browsing_in_targets(&serde_json::to_vec(&targets).unwrap()).map(AppId::get)
    }

    #[test]
    fn library_app_routes_drive_browsing() {
        assert_eq!(
            browsing("https://steamloopback.host/routes/library/app/1145350"),
            Some(1145350)
        );
        assert_eq!(
            browsing("https://steamloopback.host/routes/library/app/1145350/tab/1?show=true"),
            Some(1145350)
        );
        assert_eq!(
            browsing("https://steamloopback.host/routes/library/collection/My%20Games/1145350"),
            Some(1145350)
        );
    }

    #[test]
    fn leaving_app_details_clears_browsing() {
        assert_eq!(
            browsing("https://steamloopback.host/routes/library/home"),
            None
        );
        assert_eq!(
            browsing("https://steamloopback.host/routes/library/collection/1145350"),
            None
        );
        assert_eq!(
            browsing("https://steamloopback.host/routes/library/app/0"),
            None
        );
        assert_eq!(
            browsing("https://steamloopback.host/routes/library/app/1145350bad"),
            None
        );
        assert_eq!(
            browsing("https://another.host/routes/library/app/1145350"),
            None
        );
        assert_eq!(
            browsing("https://steamloopback.host/routes/app/1145350/overlay"),
            None
        );
    }
}
