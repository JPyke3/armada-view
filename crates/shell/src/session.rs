use crate::apps::launch::{self, Failure};
use crate::session_bar::{self, Bar};
use crate::session_host::{Connection, Window};
use crate::session_ui::Action;
use iced::widget::image;
use std::collections::VecDeque;
use std::fs;
use std::io;
use std::process::{self, Child};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

const CHECK_INTERVAL: Duration = Duration::from_millis(150);
const START_TIMEOUT: Duration = Duration::from_secs(12);
const LATE_WINDOW_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Mode {
    #[default]
    Home,
    Overview(u64),
    App(u64),
}

#[derive(Clone, Debug)]
pub(super) struct App {
    pub id: u64,
    pub desktop_id: String,
    pub label: String,
    pub preview: Option<image::Handle>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Frame {
    pub mode: Mode,
    pub apps: Vec<App>,
}

pub(super) enum Event {
    Disconnected,
    Frame(Frame),
    LaunchStatus(String, Result<(), Failure>),
}

pub(super) struct Sessions {
    requests: Sender<Request>,
    events: Receiver<Event>,
}

enum Request {
    Launch(String),
    Action(Action),
    Presenting(bool),
    Stop,
}

impl Sessions {
    pub(super) fn start(
        wm: Connection,
        pixels: (u32, u32),
        logical: iced::Size,
    ) -> io::Result<Self> {
        let (requests, incoming) = mpsc::channel();
        let (outgoing, events) = mpsc::channel();
        let from_bar = requests.clone();
        let bar = Bar::start(wm.wayland(), pixels, move |action| {
            let action = match action {
                session_bar::Action::Home => Action::Home,
                session_bar::Action::Overview => Action::ToggleOverview,
            };
            let _ = from_bar.send(Request::Action(action));
        })?;
        thread::Builder::new()
            .name("app-sessions".into())
            .spawn(move || Worker::new(wm, bar, outgoing, logical).run(incoming))?;
        Ok(Self { requests, events })
    }

    pub(super) fn launch(&self, desktop_id: String) -> Result<(), Failure> {
        self.requests
            .send(Request::Launch(desktop_id))
            .map_err(|_| Failure::NoSessions)
    }

    pub(super) fn action(&self, action: Action) {
        let _ = self.requests.send(Request::Action(action));
    }

    pub(super) fn presenting(&self, presenting: bool) {
        let _ = self.requests.send(Request::Presenting(presenting));
    }

    pub(super) fn events(&self) -> Vec<Event> {
        self.events.try_iter().collect()
    }
}

impl Drop for Sessions {
    fn drop(&mut self) {
        let _ = self.requests.send(Request::Stop);
    }
}

#[derive(Clone, Copy)]
struct Toplevel {
    id: u64,
    floating: bool,
}

impl From<&Window> for Toplevel {
    fn from(window: &Window) -> Self {
        Self {
            id: window.id,
            floating: window.floating,
        }
    }
}

struct Session {
    app: App,
    token: String,
    windows: Vec<Toplevel>,
    front: Toplevel,
}

struct Starting {
    id: u64,
    desktop_id: String,
    token: String,
    deadline: Instant,
}

type CloseQueue = VecDeque<(u64, Toplevel)>;

struct Worker {
    app_scale: u32,
    wm: Connection,
    bar: Bar,
    events: Sender<Event>,
    mode: Mode,
    shell: Option<u64>,
    sessions: Vec<Session>,
    starting: Option<Starting>,
    late: Vec<Starting>,
    children: Vec<(u64, Child)>,
    next_id: u64,
    closing: CloseQueue,
    presenting: bool,
}

impl Worker {
    fn new(wm: Connection, bar: Bar, events: Sender<Event>, logical: iced::Size) -> Self {
        Self {
            app_scale: launch::app_scale(logical),
            wm,
            bar,
            events,
            mode: Mode::Home,
            shell: None,
            sessions: Vec::new(),
            starting: None,
            late: Vec::new(),
            children: Vec::new(),
            next_id: 0,
            closing: CloseQueue::new(),
            presenting: false,
        }
    }

    fn run(mut self, incoming: Receiver<Request>) {
        loop {
            let result = match incoming.recv_timeout(CHECK_INTERVAL) {
                Ok(Request::Launch(id)) => self.launch(id),
                Ok(Request::Action(action)) => self.action(action),
                Ok(Request::Presenting(presenting)) => {
                    self.presenting = presenting;
                    if presenting {
                        self.refresh().and_then(|()| self.show(self.mode))
                    } else {
                        self.closing.clear();
                        self.bar.set_visible(false);
                        self.shell.map_or(Ok(()), |shell| self.wm.present(shell, 0))
                    }
                }
                Err(RecvTimeoutError::Timeout) if !self.presenting => continue,
                Err(RecvTimeoutError::Timeout) => {
                    let result = self.refresh();
                    self.reap();
                    result
                }
                Ok(Request::Stop) | Err(RecvTimeoutError::Disconnected) => return,
            };
            if let Err(error) = result {
                eprintln!("armada-view: managing app sessions: {error}");
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound
                        | io::ErrorKind::ConnectionRefused
                        | io::ErrorKind::ConnectionReset
                        | io::ErrorKind::ConnectionAborted
                        | io::ErrorKind::BrokenPipe
                        | io::ErrorKind::UnexpectedEof
                ) {
                    if let Some(starting) = self.starting.take() {
                        self.report(starting.desktop_id, Err(Failure::Launcher));
                    }
                    match Connection::connect(self.wm.wayland()) {
                        Ok(wm) => self.wm = wm,
                        Err(_) => {
                            let _ = self.events.send(Event::Disconnected);
                            return;
                        }
                    }
                }
            }
        }
    }

    fn publish(&self) {
        let _ = self.events.send(Event::Frame(Frame {
            mode: self.mode,
            apps: self
                .sessions
                .iter()
                .map(|session| session.app.clone())
                .collect(),
        }));
    }

    fn report(&self, desktop_id: String, result: Result<(), Failure>) {
        let _ = self.events.send(Event::LaunchStatus(desktop_id, result));
    }

    fn launch(&mut self, desktop_id: String) -> io::Result<()> {
        if !self.presenting || self.starting.is_some() {
            self.report(desktop_id, Err(Failure::Launcher));
            return Ok(());
        }
        if let Some(session) = self
            .sessions
            .iter()
            .find(|s| s.app.desktop_id == desktop_id)
        {
            let result = self.show(Mode::App(session.app.id));
            self.report(
                desktop_id,
                result.as_ref().map(|_| ()).map_err(|_| Failure::Launcher),
            );
            return result;
        }
        if let Some(index) = self.late.iter().position(|attempt| {
            attempt.desktop_id == desktop_id
                && self.children.iter().any(|(id, _)| *id == attempt.id)
        }) {
            let mut attempt = self.late.remove(index);
            attempt.deadline = Instant::now() + START_TIMEOUT;
            self.starting = Some(attempt);
            return Ok(());
        }
        self.next_id += 1;
        let id = self.next_id;
        let token = format!("{}:{id}:{}", process::id(), self.wm.wayland().display());
        match launch::spawn(&desktop_id, self.wm.wayland(), &token, self.app_scale) {
            Ok(child) => {
                self.children.push((id, child));
                self.starting = Some(Starting {
                    id,
                    desktop_id,
                    token,
                    deadline: Instant::now() + START_TIMEOUT,
                });
            }
            Err(error) => self.report(desktop_id, Err(error)),
        }
        Ok(())
    }

    fn refresh(&mut self) -> io::Result<()> {
        let windows = self.wm.windows()?;
        let shell = windows
            .iter()
            .find(|w| w.pid == process::id())
            .map(|w| w.id);
        let mut refocus = shell != self.shell && !matches!(self.mode, Mode::App(_));
        self.shell = shell;
        let mut changed = false;
        for session in &mut self.sessions {
            let was = session.windows.len();
            session
                .windows
                .retain(|old| windows.iter().any(|w| w.id == old.id));
            changed |= session.windows.len() != was;
            if !session
                .windows
                .iter()
                .any(|window| window.id == session.front.id)
            {
                if let Some(&window) = session
                    .windows
                    .iter()
                    .find(|w| !w.floating)
                    .or_else(|| session.windows.first())
                {
                    session.front = window;
                    refocus |= self.mode == Mode::App(session.app.id);
                }
            }
        }

        let mut started = None;
        for window in &windows {
            if Some(window.id) == self.shell {
                continue;
            }
            let toplevel = Toplevel::from(window);
            if let Some(session) = self
                .sessions
                .iter_mut()
                .find(|s| s.windows.iter().any(|old| old.id == window.id))
            {
                if window.focused && self.mode == Mode::App(session.app.id) {
                    session.front = toplevel;
                }
                continue;
            }
            let token = self.owner_token(window.pid).unwrap_or_default();
            if let Some(session) = self.sessions.iter_mut().find(|s| s.token == token) {
                session.windows.push(toplevel);
                if self.mode == Mode::App(session.app.id) && (window.focused || toplevel.floating) {
                    session.front = toplevel;
                    refocus = true;
                } else {
                    refocus |= window.focused;
                }
            } else if let Some(start) = self
                .starting
                .iter()
                .chain(&self.late)
                .find(|start| start.token == token)
            {
                let requested = self
                    .starting
                    .as_ref()
                    .is_some_and(|attempt| attempt.id == start.id);
                let start = if requested {
                    self.starting.take().unwrap()
                } else {
                    let index = self
                        .late
                        .iter()
                        .position(|attempt| attempt.id == start.id)
                        .unwrap();
                    self.late.remove(index)
                };
                self.sessions.push(Session {
                    app: App {
                        id: start.id,
                        desktop_id: start.desktop_id.clone(),
                        label: window_label(window, &start.desktop_id),
                        preview: None,
                    },
                    token,
                    windows: vec![toplevel],
                    front: toplevel,
                });
                if requested {
                    started = Some((start.id, start.desktop_id));
                } else {
                    refocus |= window.focused;
                }
                changed = true;
            } else {
                refocus |= window.focused;
            }
        }

        self.sessions.retain(|session| !session.windows.is_empty());
        if let Some((id, desktop_id)) = started {
            let result = if self.presenting {
                self.show(Mode::App(id))
            } else {
                self.publish();
                Ok(())
            };
            self.report(
                desktop_id,
                result.as_ref().map(|_| ()).map_err(|_| Failure::Launcher),
            );
            return result;
        }
        let wanted = self.advance_close(&windows)?.unwrap_or_else(|| {
            mode_with_live_apps(self.mode, self.sessions.iter().map(|s| s.app.id))
        });
        if wanted != self.mode || refocus {
            self.show(wanted)?;
        } else if changed {
            self.publish();
        }
        Ok(())
    }

    fn reap(&mut self) {
        let now = Instant::now();
        self.late.retain(|attempt| now < attempt.deadline);
        let mut failed = None;
        self.children
            .retain_mut(|(id, child)| match child.try_wait() {
                Ok(None) => true,
                Ok(Some(status)) => {
                    if !status.success() {
                        failed = Some(*id);
                    }
                    false
                }
                Err(err) => {
                    eprintln!("armada-view: waiting on app launcher: {err}");
                    false
                }
            });
        if let Some(start) = &self.starting {
            let error = if Some(start.id) == failed {
                Some(Failure::Exit)
            } else if now >= start.deadline {
                Some(Failure::NoWindow)
            } else {
                None
            };
            if let Some(error) = error {
                let mut start = self.starting.take().unwrap();
                self.report(start.desktop_id.clone(), Err(error));
                if matches!(error, Failure::NoWindow) {
                    start.deadline = now + LATE_WINDOW_TIMEOUT;
                    self.late.push(start);
                }
            }
        }
    }

    fn owner_token(&self, pid: u32) -> Option<String> {
        let token = process_token(pid);
        if token.is_some() {
            return token;
        }
        let owner = self
            .children
            .iter()
            .find(|(_, child)| descends_from(pid, child.id()))?
            .0;
        self.starting
            .iter()
            .chain(&self.late)
            .find(|attempt| attempt.id == owner)
            .map(|attempt| attempt.token.clone())
            .or_else(|| self.find(owner).map(|session| session.token.clone()))
    }

    fn advance_close(&mut self, windows: &[Window]) -> io::Result<Option<Mode>> {
        let Some((_, current)) = self.closing.front() else {
            return Ok(None);
        };
        let live = |id| windows.iter().any(|w| w.id == id);
        if live(current.id) {
            return Ok(None);
        }
        self.closing.retain(|(_, window)| live(window.id));
        match self.closing.front().copied() {
            Some((app, window)) => {
                self.close_toplevel(app, window)?;
                Ok(None)
            }
            None => Ok(Some(self.first_overview())),
        }
    }

    fn close_toplevel(&mut self, app: u64, window: Toplevel) -> io::Result<()> {
        if let Some(session) = self.sessions.iter_mut().find(|s| s.app.id == app) {
            session.front = window;
        }
        self.show(Mode::App(app))?;
        if let Some(session) = self
            .find(app)
            .filter(|s| s.app.desktop_id == "org.mozilla.firefox")
        {
            launch::firefox::close(self.wm.wayland(), &session.token);
            return Ok(());
        }
        self.wm.close(window.id)
    }

    fn close(&mut self, apps: impl IntoIterator<Item = u64>) -> io::Result<()> {
        self.closing = apps
            .into_iter()
            .filter_map(|id| self.find(id))
            .flat_map(|session| {
                std::iter::once(session.front)
                    .chain(
                        session
                            .windows
                            .iter()
                            .copied()
                            .filter(|w| w.id != session.front.id),
                    )
                    .map(|window| (session.app.id, window))
            })
            .collect();
        if let Some((app, window)) = self.closing.front().copied() {
            self.close_toplevel(app, window)?;
        }
        Ok(())
    }

    fn show(&mut self, mode: Mode) -> io::Result<()> {
        if let Mode::App(old) = self.mode {
            if !matches!(mode, Mode::App(id) if id == old) {
                self.bar.set_visible(false);
                let focused_in_app = self.find(old).is_some_and(|app| {
                    self.wm.windows().is_ok_and(|windows| {
                        windows
                            .iter()
                            .any(|w| w.focused && app.windows.iter().any(|old| old.id == w.id))
                    })
                });
                if focused_in_app {
                    if let Ok(png) = self.wm.capture() {
                        let preview = app_preview(&png, self.bar.height());
                        if let Some(session) = self.sessions.iter_mut().find(|s| s.app.id == old) {
                            session.app.preview = preview;
                        }
                    }
                }
            }
        }
        let (target, reserved_bottom) = match mode {
            Mode::App(id) => (
                self.find(id).map(|session| session.front.id),
                self.bar.height(),
            ),
            Mode::Home | Mode::Overview(_) => (self.shell, 0),
        };
        if let Some(window) = target {
            if let Err(err) = self.wm.present(window, reserved_bottom) {
                self.bar
                    .set_visible(self.presenting && matches!(self.mode, Mode::App(_)));
                return Err(err);
            }
        }
        self.mode = mode;
        self.bar
            .set_visible(self.presenting && matches!(mode, Mode::App(_)));
        self.publish();
        Ok(())
    }

    fn action(&mut self, action: Action) -> io::Result<()> {
        if !self.presenting {
            return Ok(());
        }
        match action {
            Action::Home => {
                self.closing.clear();
                self.show(Mode::Home)
            }
            Action::ToggleOverview => {
                self.closing.clear();
                self.show(match self.mode {
                    Mode::Home => self.first_overview(),
                    Mode::App(id) => Mode::Overview(id),
                    Mode::Overview(id) => Mode::App(id),
                })
            }
            Action::Browse(step) => {
                if let Mode::Overview(selected) = self.mode {
                    if let Some(id) = browse(self.sessions.iter().map(|s| s.app.id), selected, step)
                    {
                        self.mode = Mode::Overview(id);
                        self.publish();
                    }
                }
                Ok(())
            }
            Action::Resume(id) if self.find(id).is_some() => {
                self.closing.clear();
                self.show(Mode::App(id))
            }
            Action::Close(id) if self.find(id).is_some() => self.close([id]),
            Action::CloseAll if !self.sessions.is_empty() => {
                let ids = self
                    .sessions
                    .iter()
                    .map(|session| session.app.id)
                    .collect::<Vec<_>>();
                self.close(ids)
            }
            _ => Ok(()),
        }
    }

    fn find(&self, id: u64) -> Option<&Session> {
        self.sessions.iter().find(|s| s.app.id == id)
    }

    fn first_overview(&self) -> Mode {
        self.sessions
            .first()
            .map_or(Mode::Home, |s| Mode::Overview(s.app.id))
    }
}

fn app_preview(png: &[u8], strip: u32) -> Option<image::Handle> {
    let frame = ::image::load_from_memory_with_format(png, ::image::ImageFormat::Png).ok()?;
    let height = frame
        .height()
        .checked_sub(strip)
        .filter(|&height| height > 0)?;
    let preview = frame
        .crop_imm(0, 0, frame.width(), height)
        .thumbnail(480, 420)
        .into_rgba8();
    Some(image::Handle::from_rgba(
        preview.width(),
        preview.height(),
        preview.into_raw(),
    ))
}

fn mode_with_live_apps(mode: Mode, mut ids: impl Iterator<Item = u64>) -> Mode {
    let Some(first) = ids.next() else {
        return Mode::Home;
    };
    match mode {
        Mode::Home => Mode::Home,
        Mode::Overview(i) if i == first || ids.any(|id| id == i) => mode,
        Mode::Overview(_) => Mode::Overview(first),
        Mode::App(i) if i == first || ids.any(|id| id == i) => mode,
        Mode::App(_) => Mode::Home,
    }
}

fn browse(ids: impl Iterator<Item = u64>, selected: u64, step: i32) -> Option<u64> {
    let ids: Vec<_> = ids.collect();
    let index = ids.iter().position(|&id| id == selected)?;
    ids.get(index.checked_add_signed(step as isize)?).copied()
}

pub(crate) fn process_token(pid: u32) -> Option<String> {
    let environ = fs::read(format!("/proc/{pid}/environ")).ok()?;
    environ
        .split(|&byte| byte == 0)
        .find_map(|var| var.strip_prefix(b"ARMADA_VIEW_SESSION="))
        .and_then(|value| String::from_utf8(value.to_vec()).ok())
}

fn descends_from(mut pid: u32, ancestor: u32) -> bool {
    while pid > 1 {
        if pid == ancestor {
            return true;
        }
        let parent = fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()
            .and_then(|stat| {
                stat.rsplit_once(')')
                    .and_then(|(_, data)| data.split_whitespace().nth(1)?.parse().ok())
            });
        let Some(parent) = parent else { return false };
        pid = parent;
    }
    false
}

fn window_label(window: &Window, desktop_id: &str) -> String {
    [&window.title, &window.app_id]
        .into_iter()
        .find(|label| !label.is_empty())
        .map_or_else(|| desktop_id.to_owned(), Clone::clone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_survives_other_apps_closing() {
        assert_eq!(
            mode_with_live_apps(Mode::Overview(5), [5, 7].into_iter()),
            Mode::Overview(5)
        );
        assert_eq!(
            mode_with_live_apps(Mode::Overview(5), [7].into_iter()),
            Mode::Overview(7)
        );
        assert_eq!(
            mode_with_live_apps(Mode::Overview(5), [].into_iter()),
            Mode::Home
        );
        assert_eq!(
            mode_with_live_apps(Mode::App(5), [7].into_iter()),
            Mode::Home
        );
    }

    #[test]
    fn arrows_browse_live_app_order_and_stop_at_the_ends() {
        assert_eq!(browse([3, 7, 9].into_iter(), 7, -1), Some(3));
        assert_eq!(browse([3, 7, 9].into_iter(), 7, 1), Some(9));
        assert_eq!(browse([3, 7, 9].into_iter(), 3, -1), None);
        assert_eq!(browse([3, 7, 9].into_iter(), 9, 1), None);
    }
}
