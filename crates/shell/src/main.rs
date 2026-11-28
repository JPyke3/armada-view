//! Window for the second screen.
//!
//! The process environment decides which display the window opens on.
//! `armada-run-bottom` sets that to the bottom gamescope. This process never
//! rewrites `WAYLAND_DISPLAY`, so it cannot move itself onto the game display.

use armada_view_core::{detail, observe, visible, BOTTOM_ENV_FILE, FEED_FILE};
use iced::event::{self, Event};
use iced::widget::{column, container, text};
use iced::{Element, Fill, Subscription, Task, Theme};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn main() -> iced::Result {
    iced::application(Shell::title, Shell::update, Shell::view)
        .theme(|_| Theme::Dark)
        .window_size(iced::Size::new(960.0, 540.0))
        .centered()
        .resizable(false)
        .subscription(Shell::subscription)
        .run_with(Shell::boot)
}

struct Shell {
    host: armada_view_core::Host,
    taps: u32,
    paths: Paths,
    last_error: Option<String>,
}

struct Paths {
    device_env: DeviceEnv,
    runtime: PathBuf,
}

enum DeviceEnv {
    File(PathBuf),
    ArmadaCommand,
}

impl Shell {
    fn boot() -> (Self, Task<Message>) {
        let mut shell = Self {
            host: armada_view_core::Host::Unknown,
            taps: 0,
            paths: Paths::from_env(),
            last_error: None,
        };
        shell.refresh();
        (shell, Task::none())
    }

    fn title(state: &Self) -> String {
        let phase = visible(&state.host).label();
        match state.taps {
            0 => format!("Armada View - {phase}"),
            1 => format!("Armada View - {phase} - 1 tap"),
            n => format!("Armada View - {phase} - {n} taps"),
        }
    }

    fn update(state: &mut Self, message: Message) {
        match message {
            Message::Poll => state.refresh(),
            Message::Input(event) if is_tap(&event) => {
                state.taps = state.taps.saturating_add(1);
            }
            Message::Input(_) => {}
        }
    }

    fn view(state: &Self) -> Element<Message> {
        let taps = match state.taps {
            0 => "Taps: 0".to_string(),
            1 => "Taps: 1".to_string(),
            n => format!("Taps: {n}"),
        };
        container(
            column![
                text(visible(&state.host).label()).size(48),
                text(detail(&state.host)).size(24),
                text(taps).size(24),
            ]
            .spacing(16),
        )
        .padding(32)
        .width(Fill)
        .height(Fill)
        .into()
    }

    fn subscription(_state: &Self) -> Subscription<Message> {
        Subscription::batch([
            iced::time::every(Duration::from_millis(200)).map(|_| Message::Poll),
            event::listen().map(Message::Input),
        ])
    }

    fn refresh(&mut self) {
        match load(&self.paths) {
            Ok(host) => {
                self.host = host;
                self.last_error = None;
            }
            Err(err) => {
                if self.last_error.as_deref() != Some(err.as_str()) {
                    eprintln!("armada-view: {err}");
                    self.last_error = Some(err);
                }
            }
        }
    }
}

#[derive(Debug, Clone)]
enum Message {
    Poll,
    Input(Event),
}

fn is_tap(event: &Event) -> bool {
    matches!(
        event,
        Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left))
            | Event::Touch(iced::touch::Event::FingerPressed { .. })
    )
}

fn load(paths: &Paths) -> Result<armada_view_core::Host, String> {
    let device = read_device_env(&paths.device_env)?;
    let bottom = read_optional(&paths.runtime.join(BOTTOM_ENV_FILE))?;
    let feed = read_optional(&paths.runtime.join(FEED_FILE))?;
    observe(&device, bottom.as_deref(), feed.as_deref()).map_err(|err| format!("{err:?}"))
}

fn read_device_env(source: &DeviceEnv) -> Result<String, String> {
    match source {
        DeviceEnv::File(path) => {
            fs::read_to_string(path).map_err(|err| format!("reading {}: {err}", path.display()))
        }
        DeviceEnv::ArmadaCommand => {
            let output = std::process::Command::new("/usr/libexec/armada/device-env")
                .output()
                .map_err(|err| format!("running device-env: {err}"))?;
            if !output.status.success() {
                return Err(format!("device-env exited {}", output.status));
            }
            String::from_utf8(output.stdout)
                .map_err(|_| "device-env stdout is not utf-8".to_string())
        }
    }
}

fn read_optional(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(format!("reading {}: {err}", path.display())),
    }
}

impl Paths {
    fn from_env() -> Self {
        let runtime = std::env::var_os("ARMADA_VIEW_RUNTIME_DIR")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("/tmp"));
        let device_env = match std::env::var_os("ARMADA_VIEW_DEVICE_ENV") {
            Some(path) => DeviceEnv::File(PathBuf::from(path)),
            None => DeviceEnv::ArmadaCommand,
        };
        Self {
            device_env,
            runtime,
        }
    }
}
