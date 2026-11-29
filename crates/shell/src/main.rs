//! Window for the second screen.
//!
//! The process environment decides which display the window opens on.
//! `armada-run-bottom` sets that to the bottom gamescope. This process never
//! rewrites `WAYLAND_DISPLAY`, so it cannot move itself onto the game display.

mod apps;
#[cfg(target_os = "linux")]
mod display;
mod idle;
mod logo;
mod navigation;
mod performance;
mod screens;
mod settings;
mod status;
mod style;

use armada_view_core::{
    artwork_screen, observe, parse_manifest_name, parse_running_app, parse_selection, visible,
    AppId, ArtPresence, ArtworkScreen, GameName, Host, Selection, VisiblePhase, BOTTOM_ENV_FILE,
    FEED_FILE, THOR_BOTTOM_HEIGHT, THOR_BOTTOM_WIDTH,
};
use iced::alignment::{Horizontal, Vertical};
use iced::application::{Appearance, DefaultStyle};
use iced::gradient::{Gradient, Linear};
use iced::widget::{column, container, image, stack, text, Space};
use iced::{
    event, keyboard, mouse, touch, Background, Color, ContentFit, Element, Event, Fill, Point,
    Radians, Subscription, Task, Theme,
};
use idle::Idle;
use logo::LogoCache;
use navigation::{Action, Footer, Frame, Navigation, Screen};
use performance::Performance;
use settings::Settings;
use std::fs;
use std::io;
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn main() -> iced::Result {
    let window_size = initial_window_size();
    iced::application(Shell::title, Shell::update, Shell::view)
        .theme(|_| Theme::Dark)
        .style(Shell::style)
        .window_size(window_size)
        .scale_factor(move |_| f64::from(navigation::scale(window_size)))
        .position(iced::window::Position::Specific(Point::ORIGIN))
        .decorations(false)
        .resizable(false)
        .subscription(Shell::subscription)
        .run_with(move || Shell::boot(window_size))
}

fn initial_window_size() -> iced::Size {
    #[cfg(target_os = "linux")]
    if let Some(size) = display::output_size() {
        return size;
    }
    iced::Size::new(THOR_BOTTOM_WIDTH, THOR_BOTTOM_HEIGHT)
}

struct Shell {
    host: Host,
    artwork: ArtworkScreen,
    hero: Option<PathBuf>,
    logo: LogoCache,
    idle: Idle,
    settings: Settings,
    settings_path: Option<PathBuf>,
    settings_error: Option<&'static str>,
    navigation: Navigation,
    apps: apps::Apps,
    control: screens::SettingsUi,
    performance: Performance,
    status: status::Status,
    window_size: iced::Size,
    paths: Paths,
    last_error: Option<String>,
}

struct Paths {
    device_env: DeviceEnv,
    runtime: PathBuf,
    selection: Option<PathBuf>,
    steam_root: PathBuf,
}

enum DeviceEnv {
    File(PathBuf),
    Snapshot(String),
    ArmadaCommand,
}

struct LibraryFrame {
    screen: ArtworkScreen,
    hero: Option<PathBuf>,
    logo: Option<(PathBuf, fs::Metadata)>,
}

impl Shell {
    fn boot(window_size: iced::Size) -> (Self, Task<Message>) {
        let settings_path = Settings::path();
        let (settings, settings_error) = match settings_path.as_deref().map(Settings::load) {
            Some(Ok(Some(settings))) => (settings, None),
            Some(Err(err)) => {
                eprintln!("armada-view: reading settings: {err}");
                (Settings::from_env(), Some("Could not read saved settings."))
            }
            _ => (Settings::from_env(), None),
        };
        let mut shell = Self {
            host: Host::Unknown,
            artwork: ArtworkScreen::NoGame,
            hero: None,
            logo: LogoCache::default(),
            idle: Idle::new(Instant::now()),
            settings,
            settings_path,
            settings_error,
            navigation: Navigation::default(),
            apps: apps::Apps::default(),
            control: screens::SettingsUi::default(),
            performance: Performance::default(),
            status: status::Status::default(),
            window_size,
            paths: Paths::from_env(),
            last_error: None,
        };
        shell.refresh();
        let load_apps = apps::Apps::load();
        (shell, load_apps)
    }

    fn title(state: &Self) -> String {
        let phase = visible(&state.host);
        if phase != VisiblePhase::Presenting {
            return format!("Armada View - {}", phase.label());
        }
        let screen = state.navigation.screen();
        if state.idle.is_ambient() {
            format!("Armada View - {} (ambient)", state.artwork.title_suffix())
        } else if screen == Screen::Game {
            format!("Armada View - {}", state.artwork.title_suffix())
        } else {
            format!("Armada View - {}", screen.label())
        }
    }

    fn update(state: &mut Self, message: Message) -> Task<Message> {
        match message {
            Message::Poll => {
                state.refresh();
                if state.navigation.screen() == Screen::Settings {
                    return state.control.poll();
                }
            }
            Message::Activity { wake } if wake || !state.idle.is_ambient() => {
                state.idle.interact(Instant::now());
            }
            Message::Apps(action) => return state.apps.update(action),
            Message::Control(action) => return state.control.update(action),
            Message::Performance(section) => state.performance.select(section),
            Message::Navigate(action)
                if visible(&state.host) == VisiblePhase::Presenting && !state.idle.is_ambient() =>
            {
                state.navigate(action);
            }
            Message::SetAmbientTimeout(seconds)
                if state.navigation.screen() == Screen::Settings =>
            {
                state.set_ambient_timeout(seconds);
            }
            Message::PreviewAmbient if state.navigation.screen() == Screen::Settings => {
                state.control.close();
                state.navigation.update(Action::Close);
                state.idle.preview();
            }
            _ => {}
        }
        Task::none()
    }

    fn navigate(&mut self, action: Action) {
        let previous = self.navigation.screen();
        if previous == Screen::Apps
            && matches!(action, Action::Close | Action::Select(_))
            && (self.apps.launch_in_progress() || self.apps.dismiss_dialog())
        {
            return;
        }
        if previous == Screen::Settings {
            match action {
                Action::Back => {
                    self.control.back();
                    return;
                }
                Action::Close | Action::Select(_) if !self.control.can_close() => return,
                _ => {}
            }
        }
        self.navigation.update(action);
        let current = self.navigation.screen();
        if previous != current {
            if previous == Screen::Settings {
                self.control.close();
            }
            if current == Screen::Performance {
                self.performance.select(performance::Section::Frame);
            }
            self.performance
                .poll(Instant::now(), current == Screen::Performance);
            self.idle.interact(Instant::now());
        }
    }

    fn set_ambient_timeout(&mut self, seconds: NonZeroU64) {
        let mut settings = self.settings;
        settings.ambient_seconds = seconds;
        let result = self
            .settings_path
            .as_deref()
            .ok_or_else(|| io::Error::other("no user configuration directory"))
            .and_then(|path| settings.save(path));
        self.settings_error = match result {
            Ok(()) => {
                self.settings = settings;
                self.idle.interact(Instant::now());
                None
            }
            Err(err) => {
                eprintln!("armada-view: saving settings: {err}");
                Some("Could not save the timeout. Try again.")
            }
        };
    }

    fn style(state: &Self, theme: &Theme) -> Appearance {
        let mut style = theme.default_style();
        style.background_color =
            if visible(&state.host) == VisiblePhase::Presenting && state.idle.is_ambient() {
                Color::BLACK
            } else {
                style::FIELD
            };
        style
    }

    fn layout_size(&self) -> iced::Size {
        let scale = navigation::scale(self.window_size);
        iced::Size::new(
            self.window_size.width / scale,
            self.window_size.height / scale,
        )
    }

    fn view(state: &Self) -> Element<Message> {
        let phase = visible(&state.host);
        let host = match &state.host {
            Host::Secondary(host) if phase == VisiblePhase::Presenting => host,
            _ => return quiet(phase.label()),
        };
        if state.idle.is_ambient() {
            return match state.logo.get() {
                Some(logo) => centered_logo(&logo.ambient),
                None => Space::new(Fill, Fill).into(),
            };
        }
        let screen = state.navigation.screen();
        let settings = screen == Screen::Settings;
        let size = state.layout_size();
        let sheet = match screen {
            Screen::Game => None,
            Screen::Apps => Some(state.apps.view(size.width)),
            Screen::Performance => Some(performance::performance(
                &state.performance,
                size,
                game_name(&state.artwork),
            )),
            Screen::Settings => Some(state.control.view(
                host,
                state.window_size,
                state.settings.ambient_seconds,
                state.settings_error,
            )),
        };
        state.navigation.view(
            Frame {
                artwork: state.game_view(),
                status: state.status.view(size),
                sheet,
                footer: if settings && state.control.in_detail() {
                    Footer::Back
                } else {
                    Footer::Tabs
                },
                footer_content: if settings {
                    state.control.footer()
                } else {
                    None
                },
                fullscreen: settings && state.control.fullscreen(),
                size,
            },
            Message::Navigate,
        )
    }

    fn game_view(&self) -> Element<'_, Message> {
        let logo = self.logo.get();
        let screen = match &self.artwork {
            ArtworkScreen::NoGame => {
                let scale = navigation::scale(self.layout_size());
                container(
                    column![
                        text("No game selected")
                            .size(70.0 * scale)
                            .font(style::SEMIBOLD)
                            .color(style::INK),
                        text("Choose a game on the main screen.")
                            .size(36.0 * scale)
                            .color(style::MUTED),
                    ]
                    .spacing(24.0 * scale),
                )
                .width(Fill)
                .height(Fill)
                .align_y(Vertical::Bottom)
                .padding(
                    iced::Padding::ZERO
                        .left(56.0 * scale)
                        .right(56.0 * scale)
                        .bottom(240.0 * scale),
                )
                .style(field_style)
                .into()
            }
            ArtworkScreen::MissingArt { id, name } => missing(caption(id, name), logo.is_some()),
            ArtworkScreen::Shown { id, name } => {
                let label = caption(id, name);
                if let Some(path) = &self.hero {
                    return hero(
                        path,
                        label,
                        logo.map(|logo| &logo.active),
                        self.layout_size(),
                    );
                }
                name_only(label, logo.is_some())
            }
        };
        if let Some(logo) = logo {
            stack![screen, centered_logo(&logo.active)].into()
        } else {
            screen
        }
    }

    fn subscription(_state: &Self) -> Subscription<Message> {
        Subscription::batch([
            iced::time::every(Duration::from_millis(200)).map(|_| Message::Poll),
            event::listen_with(|event, status, _| match event {
                Event::Touch(touch::Event::FingerLifted { .. })
                | Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                | Event::Keyboard(keyboard::Event::KeyPressed { .. }) => Some(Message::Activity {
                    wake: status == event::Status::Ignored,
                }),
                Event::Touch(
                    touch::Event::FingerPressed { .. } | touch::Event::FingerMoved { .. },
                )
                | Event::Mouse(
                    mouse::Event::CursorMoved { .. }
                    | mouse::Event::ButtonPressed(_)
                    | mouse::Event::WheelScrolled { .. },
                ) => Some(Message::Activity { wake: false }),
                _ => None,
            }),
        ])
    }

    fn refresh(&mut self) {
        let previous = visible(&self.host);
        let host = load_host(&self.paths);
        let library = load_library(&self.paths);
        let mut errors = Vec::new();
        match host {
            Ok(host) => self.host = host,
            Err(err) => errors.push(err),
        }
        match library {
            Ok(frame) => {
                if game_id(&self.artwork) != game_id(&frame.screen) {
                    self.performance
                        .set_game(game_id(&frame.screen).map(AppId::get));
                }
                if self.artwork != frame.screen {
                    self.control.sync_game(game_id(&frame.screen).map(|id| {
                        (
                            id.to_string(),
                            game_name(&frame.screen).map_or_else(|| id.to_string(), str::to_owned),
                        )
                    }));
                }
                self.artwork = frame.screen;
                self.hero = frame.hero;
                self.logo.refresh(frame.logo);
            }
            Err(err) => errors.push(err),
        }
        if errors.is_empty() {
            self.last_error = None;
        } else {
            self.note_error(errors.join("; "));
        }
        let phase = visible(&self.host);
        let now = Instant::now();
        let showing_performance =
            phase == VisiblePhase::Presenting && self.navigation.screen() == Screen::Performance;
        if phase == VisiblePhase::Presenting {
            self.status.poll(now);
            if self.navigation.screen() == Screen::Game {
                self.idle
                    .poll(now, previous, phase, self.settings.ambient_timeout());
            }
        } else if previous == VisiblePhase::Presenting {
            self.apps.dismiss_dialog();
            self.control.close();
            self.navigation.update(Action::Close);
        }
        self.performance.poll(now, showing_performance);
    }

    fn note_error(&mut self, err: String) {
        if self.last_error.as_deref() != Some(err.as_str()) {
            eprintln!("armada-view: {err}");
            self.last_error = Some(err);
        }
    }
}

#[derive(Debug, Clone)]
enum Message {
    Poll,
    Activity { wake: bool },
    Navigate(Action),
    SetAmbientTimeout(NonZeroU64),
    PreviewAmbient,
    Apps(apps::Action),
    Control(screens::Action),
    Performance(performance::Section),
}

fn quiet<'a>(label: &'a str) -> Element<'a, Message> {
    container(text(label).size(40).color(secondary_ink()))
        .center(Fill)
        .style(field_style)
        .into()
}

fn name_only<'a>(label: String, has_logo: bool) -> Element<'a, Message> {
    artwork_message(text(label).size(40).color(Color::WHITE), has_logo)
}

fn missing<'a>(label: String, has_logo: bool) -> Element<'a, Message> {
    let body = column![
        text(label).size(40).color(Color::WHITE),
        text("Artwork unavailable").size(24).color(secondary_ink()),
    ]
    .spacing(12)
    .align_x(Horizontal::Center);
    artwork_message(body, has_logo)
}

fn artwork_message<'a>(
    body: impl Into<Element<'a, Message>>,
    has_logo: bool,
) -> Element<'a, Message> {
    let field = container(body).center(Fill).style(field_style);
    if has_logo {
        field.align_y(Vertical::Bottom).padding([56, 48]).into()
    } else {
        field.into()
    }
}

fn centered_logo<'a>(handle: &image::Handle) -> Element<'a, Message> {
    container(
        image::Image::new(handle.clone())
            .content_fit(ContentFit::Contain)
            .width(logo::WIDTH)
            .height(logo::HEIGHT),
    )
    .center(Fill)
    .into()
}

fn hero<'a>(
    path: &'a Path,
    label: String,
    logo: Option<&image::Handle>,
    size: iced::Size,
) -> Element<'a, Message> {
    let picture = image::Image::new(image::Handle::from_path(path))
        .content_fit(ContentFit::Cover)
        .width(Fill)
        .height(Fill);
    let scale = navigation::scale(size);
    let padding = iced::Padding::ZERO
        .left(56.0 * scale)
        .right(148.0 * scale)
        .bottom(104.0 * scale);
    let title: Element<'_, Message> = match logo {
        Some(handle) => {
            container(image::Image::new(handle.clone()).content_fit(ContentFit::Contain))
                .max_width(500.0 * scale)
                .max_height(230.0 * scale)
                .into()
        }
        None => text(label)
            .size(70.0 * scale)
            .font(style::SEMIBOLD)
            .color(style::INK)
            .into(),
    };
    let caption = container(
        column![
            text("N O W   P L A Y I N G")
                .size(24.0 * scale)
                .font(style::SEMIBOLD)
                .color(style::INK),
            title,
        ]
        .spacing(28.0 * scale),
    )
    .width(Fill)
    .height(Fill)
    .padding(padding)
    .align_y(Vertical::Bottom)
    .align_x(Horizontal::Left)
    .style(scrim_style);
    stack![picture, caption].width(Fill).height(Fill).into()
}

fn caption(id: &AppId, name: &Option<GameName>) -> String {
    match name {
        Some(name) => name.as_str().to_string(),
        None => id.to_string(),
    }
}

fn game_id(screen: &ArtworkScreen) -> Option<AppId> {
    match screen {
        ArtworkScreen::Shown { id, .. } | ArtworkScreen::MissingArt { id, .. } => Some(*id),
        ArtworkScreen::NoGame => None,
    }
}

fn game_name(screen: &ArtworkScreen) -> Option<&str> {
    match screen {
        ArtworkScreen::Shown { name, .. } | ArtworkScreen::MissingArt { name, .. } => {
            name.as_ref().map(GameName::as_str)
        }
        ArtworkScreen::NoGame => None,
    }
}

fn secondary_ink() -> Color {
    style::MUTED
}

fn field_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(style::FIELD)),
        ..container::Style::default()
    }
}

fn scrim_style(_theme: &Theme) -> container::Style {
    let transparent = Color {
        a: 0.0,
        ..style::FIELD
    };
    let scrim = Linear::new(Radians::PI)
        .add_stop(
            0.0,
            Color {
                a: 0.84,
                ..style::FIELD
            },
        )
        .add_stop(0.23, transparent)
        .add_stop(0.49, transparent)
        .add_stop(
            1.0,
            Color {
                a: 0.88,
                ..style::FIELD
            },
        );
    container::Style {
        background: Some(Background::Gradient(Gradient::Linear(scrim))),
        ..container::Style::default()
    }
}

fn load_host(paths: &Paths) -> Result<Host, String> {
    let device = read_device_env(&paths.device_env)?;
    let bottom = read_text(&paths.runtime.join(BOTTOM_ENV_FILE))?;
    let feed = read_text(&paths.runtime.join(FEED_FILE))?;
    observe(&device, bottom.as_deref(), feed.as_deref()).map_err(|err| format!("{err:?}"))
}

fn load_library(paths: &Paths) -> Result<LibraryFrame, String> {
    let selection = read_selection(paths)?;
    let selection = fill_name(paths, selection)?;
    let (hero, logo) = if let Selection::App { id, .. } = &selection {
        let cache = paths.steam_root.join("appcache/librarycache");
        let app = cache.join(id.to_string());
        let hero = library_asset([
            app.join("library_hero.jpg"),
            app.join("library_hero.png"),
            cache.join(format!("{id}_library_hero.jpg")),
        ])?
        .map(|(path, _)| path);
        let logo = library_asset([app.join("logo.png"), cache.join(format!("{id}_logo.png"))])
            .ok()
            .flatten()
            .or_else(|| logo::find_hashed(&app));
        (hero, logo)
    } else {
        (None, None)
    };
    let art = if hero.is_some() {
        ArtPresence::Present
    } else {
        ArtPresence::Absent
    };
    Ok(LibraryFrame {
        screen: artwork_screen(selection, art),
        hero,
        logo,
    })
}

fn read_selection(paths: &Paths) -> Result<Selection, String> {
    if let Some(path) = &paths.selection {
        return match read_text(path)? {
            Some(text) => parse_selection(&text).map_err(|err| format!("selection: {err:?}")),
            None => Ok(Selection::None),
        };
    }
    let path = paths.steam_root.join("registry.vdf");
    match read_text(&path)? {
        Some(text) => parse_running_app(&text).map_err(|err| format!("registry: {err:?}")),
        None => Ok(Selection::None),
    }
}

fn fill_name(paths: &Paths, selection: Selection) -> Result<Selection, String> {
    let Selection::App { id, name: None } = selection else {
        return Ok(selection);
    };
    let path = paths
        .steam_root
        .join(format!("steamapps/appmanifest_{id}.acf"));
    match read_text(&path)? {
        Some(text) => Ok(Selection::App {
            id,
            name: parse_manifest_name(&text),
        }),
        None => Ok(Selection::App { id, name: None }),
    }
}

fn library_asset(
    candidates: impl IntoIterator<Item = PathBuf>,
) -> Result<Option<(PathBuf, fs::Metadata)>, String> {
    for path in candidates {
        match path.metadata() {
            Ok(meta) if meta.is_file() => return Ok(Some((path, meta))),
            Ok(_) => continue,
            Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
            Err(err) => return Err(format!("reading {}: {err}", path.display())),
        }
    }
    Ok(None)
}

fn read_device_env(source: &DeviceEnv) -> Result<String, String> {
    match source {
        DeviceEnv::File(path) => {
            read_text(path)?.ok_or_else(|| format!("reading {}: not found", path.display()))
        }
        DeviceEnv::Snapshot(text) => Ok(text.clone()),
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

fn read_text(path: &Path) -> Result<Option<String>, String> {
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
            None => std::env::var("ARMADA_VIEW_DEVICE_PROFILE")
                .map(DeviceEnv::Snapshot)
                .unwrap_or(DeviceEnv::ArmadaCommand),
        };
        let selection = std::env::var_os("ARMADA_VIEW_SELECTION").map(PathBuf::from);
        let steam_root = std::env::var_os("ARMADA_VIEW_STEAM_ROOT")
            .or_else(|| std::env::var_os("STEAM_ROOT"))
            .map(PathBuf::from)
            .unwrap_or_else(default_steam_root);
        Self {
            device_env,
            runtime,
            selection,
            steam_root,
        }
    }
}

fn default_steam_root() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
        .join(".local/share/Steam")
}
