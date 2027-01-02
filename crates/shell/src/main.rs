//! Window for the second screen.

mod apps;
mod display;
mod icons;
mod idle;
mod logo;
mod motion;
mod navigation;
mod performance;
mod power;
mod screens;
mod scroll;
mod session;
mod session_bar;
mod session_host;
mod session_ui;
mod settings;
mod status;
mod steam;
mod style;

use armada_view_core::{
    artwork_screen, observe, parse_manifest_name, parse_selection, visible, AppId, ArtPresence,
    ArtworkScreen, GameName, Host, Selection, VisiblePhase, BOTTOM_ENV_FILE, FEED_FILE,
    THOR_BOTTOM_HEIGHT, THOR_BOTTOM_WIDTH,
};
use iced::alignment::{Horizontal, Vertical};
use iced::application::{Appearance, DefaultStyle};
use iced::widget::{column, container, stack, text, Space};
use iced::{
    event, keyboard, mouse, touch, Background, Color, ContentFit, Element, Event, Fill, Padding,
    Point, Size, Subscription, Task, Theme, Vector,
};
use idle::Idle;
use logo::{ArtworkCache, Hero};
use motion::{AmbientFrame, Motion};
use navigation::{Action, Footer, Frame, Navigation, Screen};
use performance::Performance;
use settings::Settings;
use std::cell::Cell;
use std::fs;
use std::io;
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn inside_flatpak() -> bool {
    Path::new("/.flatpak-info").is_file()
}

fn main() -> iced::Result {
    if std::env::args_os().nth(1).as_deref() == Some("--version".as_ref()) {
        println!("Armada View {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if std::env::args_os().nth(1).as_deref() == Some("--icon-license".as_ref()) {
        print!("{}", include_str!("../assets/lucide/LICENSE"));
        return Ok(());
    }
    if std::env::args_os().nth(1).as_deref() == Some("--font-license".as_ref()) {
        print!("{}", include_str!("../assets/nunito-sans/OFL.txt"));
        return Ok(());
    }
    let windowed = std::env::var("ARMADA_VIEW_WINDOWED").as_deref() == Ok("1");
    let desktop_scale = if windowed { 0.5 } else { 1.0 };
    let fallback_size = Size::new(THOR_BOTTOM_WIDTH, THOR_BOTTOM_HEIGHT);
    let host = if windowed {
        Err(apps::launch::Failure::NoBottom)
    } else {
        session_host()
    };
    let (_socket, window_size, session_connection) = match host {
        Ok((socket, output, connection)) => (
            Some(socket),
            output.logical,
            Ok((connection, output.pixels)),
        ),
        Err(reason) => (
            None,
            if windowed {
                fallback_size
            } else {
                display::output_size().map_or(fallback_size, |size| size.logical)
            },
            Err(reason),
        ),
    };
    iced::application(Shell::title, Shell::update, Shell::view)
        .font(include_bytes!("../assets/nunito-sans/Regular.ttf").as_slice())
        .font(include_bytes!("../assets/nunito-sans/Bold.ttf").as_slice())
        .theme(|_| Theme::Dark)
        .style(Shell::style)
        .window_size(iced::Size::new(
            window_size.width * desktop_scale,
            window_size.height * desktop_scale,
        ))
        .scale_factor(move |_| f64::from(navigation::scale(window_size) * desktop_scale))
        .position(if windowed {
            iced::window::Position::Default
        } else {
            iced::window::Position::Specific(Point::ORIGIN)
        })
        .decorations(windowed)
        .resizable(false)
        .subscription(Shell::subscription)
        .run_with(move || Shell::boot(window_size, session_connection))
}

fn session_host() -> Result<
    (
        apps::launch::LaunchSocket,
        display::OutputSize,
        session_host::Connection,
    ),
    apps::launch::Failure,
> {
    use apps::launch::{BottomDisplay, Failure};
    let bottom = BottomDisplay::for_shell().ok_or(Failure::NoBottom)?;
    let socket = bottom.pin().ok_or(Failure::NoBottom)?;
    let output = display::output_size_on(socket.path()).ok_or(Failure::NoSessions)?;
    let connection = session_host::Connection::connect(socket.path()).map_err(|err| {
        eprintln!("armada-view: connecting to Gamescope app sessions: {err}");
        Failure::NoSessions
    })?;
    Ok((socket, output, connection))
}

struct Shell {
    host: Host,
    power: Option<power::Monitor>,
    artwork: ArtworkScreen,
    images: ArtworkCache,
    tracker: std::sync::Arc<std::sync::Mutex<steam::Tracker>>,
    focus: Option<steam::Focus>,
    idle: Idle,
    settings: Settings,
    settings_path: Option<PathBuf>,
    settings_error: Option<&'static str>,
    navigation: Navigation,
    motion: Motion,
    software_renderer: Cell<bool>,
    apps: apps::Apps,
    sessions: Result<session::Sessions, apps::launch::Failure>,
    session_frame: session::Frame,
    overview_position: scroll::pages::Position,
    control: screens::SettingsUi,
    performance: Performance,
    status: status::Status,
    window_size: iced::Size,
    paths: Paths,
    library_poll: Option<Instant>,
    library_pending: bool,
    running_game: Option<(AppId, Option<GameName>)>,
    last_error: Option<String>,
}

struct Paths {
    device_env: DeviceEnv,
    runtime: PathBuf,
    selection: Option<PathBuf>,
    steam_root: PathBuf,
    steam_proc: Option<PathBuf>,
    steam_registry: PathBuf,
    steam_targets: Option<PathBuf>,
}

enum DeviceEnv {
    File(PathBuf),
    Snapshot(String),
    ArmadaCommand,
}

#[derive(Debug, Clone)]
struct LibraryFrame {
    running: Option<(AppId, Option<GameName>)>,
    screen: ArtworkScreen,
    images: ArtworkCache,
}

impl Shell {
    fn boot(
        window_size: iced::Size,
        sessions: Result<(session_host::Connection, (u32, u32)), apps::launch::Failure>,
    ) -> (Self, Task<Message>) {
        let settings_path = Settings::path();
        let (settings, settings_error) = match settings_path.as_deref().map(Settings::load) {
            Some(Ok(Some(settings))) => (settings, None),
            Some(Err(err)) => {
                eprintln!("armada-view: reading settings: {err}");
                (Settings::from_env(), Some("Could not read saved settings."))
            }
            _ => (Settings::from_env(), None),
        };
        let (send, events) = iced::futures::channel::mpsc::unbounded();
        let mut shell = Self {
            host: Host::Unknown,
            power: None,
            artwork: ArtworkScreen::NoGame,
            images: ArtworkCache::default(),
            tracker: Default::default(),
            focus: None,
            idle: Idle::new(Instant::now()),
            settings,
            settings_path,
            settings_error,
            navigation: Navigation::default(),
            motion: Motion::default(),
            software_renderer: Cell::default(),
            apps: apps::Apps::default(),
            sessions: sessions.and_then(|(wm, pixels)| {
                session::Sessions::start(wm, pixels, window_size, send).map_err(|err| {
                    eprintln!("armada-view: setting up app navigation: {err}");
                    apps::launch::Failure::NoSessions
                })
            }),
            session_frame: session::Frame::default(),
            overview_position: Default::default(),
            control: screens::SettingsUi::default(),
            performance: Performance::default(),
            status: status::Status::default(),
            window_size,
            paths: Paths::from_env(),
            library_poll: None,
            library_pending: false,
            running_game: None,
            last_error: None,
        };
        shell.refresh();
        let tasks = Task::batch([
            apps::Apps::load(),
            shell.poll_library(),
            Task::run(events, Message::Session),
        ]);
        (shell, tasks)
    }

    fn title(state: &Self) -> String {
        let phase = visible(&state.host);
        if phase != VisiblePhase::Presenting {
            return format!("Armada View - {}", phase.label());
        }
        let screen = state.navigation.screen();
        if state.idle.is_ambient() {
            format!("Armada View - {} (ambient)", state.artwork.title_suffix())
        } else if matches!(state.session_frame.mode, session::Mode::Overview(_)) {
            "Armada View - Overview".into()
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
                let library = state.poll_library();
                return if visible(&state.host) == VisiblePhase::Presenting
                    && state.navigation.screen() == Screen::Settings
                {
                    Task::batch([library, state.control.poll()])
                } else {
                    library
                };
            }
            Message::Focus(focus) => {
                state.focus = focus;
                if state.running_game.is_none() {
                    state.library_poll = None;
                    return state.poll_library();
                }
            }
            Message::Library(result) => {
                state.library_pending = false;
                if visible(&state.host) != VisiblePhase::Presenting || state.library_poll.is_none()
                {
                    return state.poll_library();
                }
                match result {
                    Ok(frame) => state.apply_library(frame),
                    Err(error) => state.note_error(error),
                }
            }
            Message::Activity { wake } if wake || !state.idle.is_ambient() => {
                state.idle.interact(Instant::now());
            }
            Message::Apps(action) => {
                return state.apps.update(action, |id| {
                    state
                        .sessions
                        .as_ref()
                        .map_err(|reason| *reason)?
                        .launch(id)
                });
            }
            Message::WindowOpened(id) => {
                return iced::window::change_mode(id, iced::window::Mode::Fullscreen);
            }
            Message::Session(event) => return state.session_event(event),
            Message::SessionDrawn(now) => {
                if let Some(pending) = state.session_frame.pending.filter(|&at| at <= now) {
                    state.session_frame.pending = None;
                    if let Ok(sessions) = &state.sessions {
                        sessions.drawn(pending);
                    }
                }
            }
            Message::OverviewSwipe(swipe) => {
                if let Some(action) = state.overview_swipe(swipe) {
                    if let Ok(sessions) = &state.sessions {
                        sessions.action(action);
                    }
                }
            }
            Message::SessionUi(action) => {
                if let Ok(sessions) = &state.sessions {
                    sessions.action(action);
                    state.idle.interact(Instant::now());
                }
            }
            Message::Control(action) => {
                let previous = state.control.depth();
                let task = state.control.update(action);
                state.animate_settings_page(previous);
                return task;
            }
            Message::PerformanceSwipe(swipe)
                if state.navigation.screen() == Screen::Performance =>
            {
                if let Some(action) = state.performance.swipe(swipe) {
                    state.navigate(action);
                }
            }
            Message::Performance(overlay) if state.navigation.screen() == Screen::Performance => {
                state.performance.select(overlay);
                state.performance.poll(
                    Instant::now(),
                    visible(&state.host) == VisiblePhase::Presenting,
                );
            }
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
                state.motion = Motion::default();
                state.idle.preview(Instant::now());
            }
            Message::Animate => {}
            _ => {}
        }
        Task::none()
    }

    fn overview_index(&self, selected: u64) -> usize {
        self.session_frame
            .apps
            .iter()
            .position(|app| app.id == selected)
            .unwrap_or(0)
    }

    fn overview_swipe(&mut self, swipe: scroll::pages::Swipe) -> Option<session_ui::Action> {
        use scroll::pages::Swipe;
        let session::Mode::Overview(selected) = self.session_frame.mode else {
            return None;
        };
        let index = self.overview_index(selected);
        match swipe {
            Swipe::Move(page) => self.overview_position.follow(page),
            Swipe::Cancel => self.overview_position.settle(index, index),
            Swipe::Snap(page) => {
                let selected = self.session_frame.apps.get(page)?.id;
                self.overview_position.settle(index, page);
                self.session_frame.mode = session::Mode::Overview(selected);
                return Some(session_ui::Action::Select(selected));
            }
            Swipe::Tap(point) => {
                return session_ui::tap(
                    self.layout_size(),
                    &self.session_frame.apps,
                    self.overview_position.at(index, Instant::now()),
                    point,
                )
            }
            Swipe::Back => return Some(session_ui::Action::ToggleOverview),
            Swipe::Down => {}
        }
        None
    }

    fn session_event(&mut self, event: session::Event) -> Task<Message> {
        match event {
            session::Event::Disconnected => return iced::exit(),
            session::Event::Frame(frame) => {
                if frame.mode != self.session_frame.mode {
                    self.idle.interact(Instant::now());
                }
                if self.session_frame.mode != frame.mode
                    || self.session_frame.apps.len() != frame.apps.len()
                {
                    self.overview_position = Default::default();
                }
                self.session_frame = frame;
            }
            session::Event::LaunchStatus(id, result) => {
                let _ = self
                    .apps
                    .update(apps::Action::LaunchStatus(id, result), |_| {
                        Err(apps::launch::Failure::Launcher)
                    });
                if result.is_ok() {
                    self.navigation.update(Action::Close);
                    self.motion = Motion::default();
                }
            }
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
                    let depth = self.control.depth();
                    self.control.back();
                    self.animate_settings_page(depth);
                    return;
                }
                Action::Close | Action::Select(_) if !self.control.can_close(action) => return,
                _ => {}
            }
        }
        self.navigation.update(action);
        let current = self.navigation.screen();
        if previous != current {
            let now = Instant::now();
            match (previous.tab_position(), current.tab_position()) {
                (None, Some(_)) => {
                    self.motion.sheet.start(1.0, 0.0, now, 400);
                    self.motion.page = Default::default();
                    self.motion.tab = Default::default();
                }
                (Some(from), Some(to)) => {
                    self.motion.tab.start(
                        self.motion.tab.value(now, !self.software_renderer.get()),
                        to,
                        now,
                        290,
                    );
                    self.motion.page.start((to - from).signum(), 0.0, now, 320);
                }
                (_, None) => self.motion = Motion::default(),
            }
            if previous == Screen::Settings {
                self.control.close();
            }
            self.performance.poll(now, current == Screen::Performance);
            self.idle.interact(now);
        }
    }

    fn animate_settings_page(&mut self, previous: i8) {
        let direction = (self.control.depth() - previous).signum();
        if self.navigation.screen() == Screen::Settings && direction != 0 {
            self.motion
                .page
                .start(f32::from(direction), 0.0, Instant::now(), 320);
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

    fn style(_state: &Self, theme: &Theme) -> Appearance {
        Appearance {
            background_color: style::FIELD,
            ..theme.default_style()
        }
    }

    fn layout_size(&self) -> iced::Size {
        let scale = navigation::scale(self.window_size);
        iced::Size::new(
            self.window_size.width / scale,
            self.window_size.height / scale,
        )
    }

    fn view(state: &Self) -> Element<'_, Message> {
        let phase = visible(&state.host);
        let host = match &state.host {
            Host::Secondary(host) if phase == VisiblePhase::Presenting => host,
            _ => return quiet(phase.label()),
        };
        let now = Instant::now();
        let size = state.layout_size();
        let controls = |page| navigation::single_contact(page, &state.software_renderer);
        if let session::Mode::Overview(selected) = state.session_frame.mode {
            let position = state
                .overview_position
                .at(state.overview_index(selected), now);
            return controls(session_ui::overview(
                &state.session_frame.apps,
                &state.apps,
                position,
                size,
            ));
        }
        let animate = !state.software_renderer.get();
        if let Some(start) = state.idle.ambient_since() {
            let at = if animate {
                now
            } else {
                start + AmbientFrame::DURATION
            };
            return state.game_view(size, Some(AmbientFrame::at(start, at)), size.height);
        }
        let screen = state.navigation.screen();
        let settings = screen == Screen::Settings;
        let sheet = match screen {
            Screen::Game => None,
            Screen::Apps => Some(state.apps.view(size.width)),
            Screen::Performance => return controls(state.performance.view(size)),
            Screen::Settings => Some(state.control.view(
                host,
                state.window_size,
                state.settings.ambient_seconds,
                state.settings_error,
            )),
        };
        let fullscreen = settings && state.control.fullscreen();
        let sheet_lift = state.motion.sheet.value(now, animate);
        let mut artwork = if fullscreen || (!animate && sheet.is_some()) {
            Space::new(Fill, Fill).into()
        } else {
            let visible = if sheet.is_some() {
                navigation::visible_artwork_height(size, sheet_lift)
            } else {
                size.height
            };
            state.game_view(size, None, visible)
        };
        if screen == Screen::Game && !state.session_frame.apps.is_empty() {
            artwork = stack![artwork, session_ui::dock(state.session_cards(), size)].into();
        }
        controls(Navigation::view(
            Frame {
                artwork,
                status: state.status.view(size),
                sheet,
                footer: if settings && state.control.depth() != 0 {
                    Footer::Back
                } else {
                    Footer::Tabs
                },
                footer_content: if settings {
                    state.control.footer()
                } else {
                    None
                },
                fullscreen,
                size,
                sheet_lift,
                page_offset: state.motion.page.value(now, animate),
                tab_position: state.motion.tab.value(now, animate),
            },
            Message::Navigate,
        ))
    }

    fn session_cards(&self) -> Vec<session_ui::Card<'_>> {
        self.session_frame
            .apps
            .iter()
            .map(|app| self.apps.session_card(app))
            .collect()
    }

    fn game_view(
        &self,
        size: Size,
        ambient: Option<AmbientFrame>,
        visible: f32,
    ) -> Element<'_, Message> {
        let scale = navigation::scale(size);
        let padding = hero_padding(scale);
        let hero = self.images.hero();
        let frame = ambient.as_ref();
        let dim = frame.map_or(0.0, |frame| frame.dim);
        let logo = self.images.logo();
        let initial_logo = logo.map(|logo| {
            if hero.is_some() {
                ContentFit::ScaleDown.fit(logo.size, Size::new(500.0 * scale, 230.0 * scale))
            } else {
                ContentFit::Contain.fit(logo.size, Size::new(440.0, 180.0))
            }
        });
        let mut scene = stack![].width(Fill).height(Fill);
        if dim < 1.0 {
            scene = scene.push(self.game_art(
                hero.map(|handle| Hero { handle, visible }),
                initial_logo,
                scale,
            ));
            if frame.is_some() {
                scene = scene.push(self.status.view(size));
            }
        }
        if dim > 0.0 {
            scene = scene.push(container(Space::new(Fill, Fill)).style(move |_| {
                container::Style::from(Color {
                    a: dim,
                    ..Color::BLACK
                })
            }));
        }
        if let (Some(logo), Some(initial)) = (logo, initial_logo) {
            let start = if hero.is_some() {
                Point::new(padding.left, size.height - padding.bottom - initial.height)
            } else {
                centered(size, initial)
            };
            let end = ContentFit::Contain
                .fit(logo.size, Size::new(size.width * 0.68, size.height * 0.36));
            let travel = frame.map_or(0.0, |frame| frame.travel);
            let lerp = |from, to| from + (to - from) * travel;
            let bounds = Size::new(
                lerp(initial.width, end.width),
                lerp(initial.height, end.height),
            );
            let end = centered(size, end);
            let offset = Vector::new(lerp(start.x, end.x), lerp(start.y, end.y));
            let grayscale = frame.map_or(0.0, |frame| frame.grayscale);
            scene = scene.push(motion::slide(
                container(logo.view(bounds, grayscale, dim))
                    .width(Fill)
                    .height(Fill),
                offset,
            ));
        }
        scene.into()
    }

    fn game_art<'a>(
        &'a self,
        hero: Option<Hero<'a>>,
        logo: Option<Size>,
        scale: f32,
    ) -> Element<'a, Message> {
        match &self.artwork {
            ArtworkScreen::NoGame => container(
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
            .into(),
            ArtworkScreen::MissingArt { id, name } => {
                artwork_message(caption(id, name), logo.is_some(), true)
            }
            ArtworkScreen::Shown { id, name } => {
                let label = caption(id, name);
                if let Some(handle) = hero {
                    hero_art(handle, label, logo, scale)
                } else {
                    artwork_message(label, logo.is_some(), false)
                }
            }
        }
    }

    fn subscription(state: &Self) -> Subscription<Message> {
        let now = Instant::now();
        let ambient_animating = state
            .idle
            .ambient_since()
            .is_some_and(|start| now.saturating_duration_since(start) < AmbientFrame::DURATION);
        let animate = if state.overview_position.animate(now)
            || state.performance.animating(now)
            || (!state.software_renderer.get() && (state.motion.active(now) || ambient_animating))
        {
            iced::window::frames().map(|_| Message::Animate)
        } else {
            Subscription::none()
        };
        let fullscreen = if matches!(state.sessions, Err(apps::launch::Failure::NoBottom)) {
            Subscription::none()
        } else {
            iced::window::open_events().map(Message::WindowOpened)
        };
        let focus = if state.paths.selection.is_none() {
            Subscription::run(steam::focus_changes).map(Message::Focus)
        } else {
            Subscription::none()
        };
        let handoff = if state.session_frame.pending.is_some() {
            iced::window::frames().map(Message::SessionDrawn)
        } else {
            Subscription::none()
        };
        Subscription::batch([
            handoff,
            focus,
            animate,
            fullscreen,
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
        let host = load_host(&mut self.paths);
        let mut errors = Vec::new();
        match host {
            Ok(host) => self.host = host,
            Err(err) => errors.push(err),
        }
        if let Some(path) = &self.paths.selection {
            let library = fixture_selection(path).and_then(|selected| {
                load_library(
                    &self.paths.steam_root,
                    selected,
                    Selection::None,
                    0,
                    self.images.clone(),
                )
            });
            match library {
                Ok(frame) => self.apply_library(frame),
                Err(err) => errors.push(err),
            }
        }
        if errors.is_empty() {
            self.last_error = None;
        } else {
            self.note_error(errors.join("; "));
        }
        if self.power.is_none() {
            self.power = power::Monitor::from_env(&self.host);
        }
        let woke = self
            .power
            .as_mut()
            .is_some_and(|power| power.poll(&mut self.host));
        let phase = visible(&self.host);
        let now = Instant::now();
        let resumed = woke || (previous == VisiblePhase::Suspended && phase != previous);
        if resumed {
            self.idle.interact(now);
            self.library_poll = None;
            self.performance.resume(now);
        }
        let showing_performance =
            phase == VisiblePhase::Presenting && self.navigation.screen() == Screen::Performance;
        if phase != previous || resumed {
            if let Ok(sessions) = &self.sessions {
                sessions.presenting(phase == VisiblePhase::Presenting);
            }
        }
        if phase == VisiblePhase::Presenting {
            self.status.poll(now);
            if self.navigation.screen() == Screen::Game
                && self.session_frame.mode == session::Mode::Home
            {
                self.idle
                    .poll(now, previous, phase, self.settings.ambient_timeout());
            }
        } else if previous == VisiblePhase::Presenting {
            self.library_poll = None;
            self.motion.finish();
            self.apps.dismiss_dialog();
            if !matches!(phase, VisiblePhase::Suspended | VisiblePhase::OutputDark) {
                self.control.interrupt();
                self.navigation.update(Action::Close);
            }
        }
        self.performance.poll(now, showing_performance);
    }

    fn poll_library(&mut self) -> Task<Message> {
        let now = Instant::now();
        if self.paths.selection.is_some()
            || self.library_pending
            || visible(&self.host) != VisiblePhase::Presenting
            || self
                .library_poll
                .is_some_and(|since| now.duration_since(since) < Duration::from_millis(750))
        {
            return Task::none();
        }
        self.library_poll = Some(now);
        self.library_pending = true;
        let root = self.paths.steam_root.clone();
        let proc = self.paths.steam_proc.clone();
        let registry = self.paths.steam_registry.clone();
        let targets = self.paths.steam_targets.clone();
        let focus = self.focus.clone();
        let tracker = self.tracker.clone();
        let images = self.images.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let mut running =
                        tracker
                            .lock()
                            .unwrap()
                            .running_app(&root, &registry, proc.as_deref());
                    if let (
                        Selection::App { id, name },
                        Some(Selection::App {
                            id: focused,
                            name: known,
                        }),
                    ) = (&mut running, focus.clone().map(steam::Focus::selection))
                    {
                        if *id == focused {
                            *name = known;
                        }
                    }
                    let account = focus.as_ref().map_or(0, |focus| focus.account);
                    let browsing = if running == Selection::None {
                        focus
                            .map(steam::Focus::selection)
                            .unwrap_or_else(|| steam::browsing_app(targets.as_deref()))
                    } else {
                        Selection::None
                    };
                    load_library(&root, running, browsing, account, images)
                })
                .await
                .map_err(|err| err.to_string())?
            },
            Message::Library,
        )
    }

    fn apply_library(&mut self, frame: LibraryFrame) {
        if self.artwork != frame.screen || self.running_game != frame.running {
            self.idle.interact(Instant::now());
            self.control
                .sync_game(&frame.screen, frame.running.is_some());
        }
        if self.running_game != frame.running {
            self.performance
                .set_game(frame.running.as_ref().map(|(id, _)| id.get()));
            self.running_game = frame.running;
        }
        self.artwork = frame.screen;
        self.images = frame.images;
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
    Animate,
    Poll,
    Focus(Option<steam::Focus>),
    Library(Result<LibraryFrame, String>),
    Activity { wake: bool },
    Navigate(Action),
    SetAmbientTimeout(NonZeroU64),
    PreviewAmbient,
    WindowOpened(iced::window::Id),
    Apps(apps::Action),
    Session(session::Event),
    SessionDrawn(Instant),
    OverviewSwipe(scroll::pages::Swipe),
    SessionUi(session_ui::Action),
    Control(screens::Action),
    Performance(performance::Overlay),
    PerformanceSwipe(scroll::pages::Swipe),
}

fn quiet<'a>(label: &'a str) -> Element<'a, Message> {
    container(text(label).size(40).color(secondary_ink()))
        .center(Fill)
        .style(field_style)
        .into()
}

fn artwork_message<'a>(label: String, has_logo: bool, missing: bool) -> Element<'a, Message> {
    let body = column![]
        .spacing(12)
        .align_x(Horizontal::Center)
        .push(text(label).size(40).center().color(Color::WHITE))
        .push_maybe(missing.then(|| text("Artwork unavailable").size(24).color(secondary_ink())));
    let field = container(body).center(Fill).style(field_style);
    if has_logo {
        field.align_y(Vertical::Bottom).padding([56, 48]).into()
    } else {
        field.into()
    }
}

fn centered(viewport: Size, content: Size) -> Point {
    Point::new(
        (viewport.width - content.width) / 2.0,
        (viewport.height - content.height) / 2.0,
    )
}

fn hero_padding(scale: f32) -> Padding {
    Padding::ZERO
        .left(56.0 * scale)
        .right(148.0 * scale)
        .bottom(104.0 * scale)
}

fn hero_art<'a>(
    picture: Hero<'a>,
    label: String,
    logo: Option<Size>,
    scale: f32,
) -> Element<'a, Message> {
    let title: Element<'_, Message> = match logo {
        Some(size) => Space::with_height(size.height).into(),
        None => text(label)
            .size(70.0 * scale)
            .font(style::SEMIBOLD)
            .color(style::INK)
            .into(),
    };
    let caption = container(title)
        .width(Fill)
        .height(Fill)
        .padding(hero_padding(scale))
        .align_y(Vertical::Bottom)
        .align_x(Horizontal::Left);
    stack![Element::new(picture), caption]
        .width(Fill)
        .height(Fill)
        .into()
}

fn caption(id: &AppId, name: &Option<GameName>) -> String {
    match name {
        Some(name) => {
            let mut chars = name.as_str().chars();
            let mut title: String = chars.by_ref().take(40).collect();
            if chars.next().is_some() {
                title.truncate(title.trim_end().len());
                title.push('…');
            }
            title
        }
        None => id.to_string(),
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

fn load_host(paths: &mut Paths) -> Result<Host, String> {
    let device = read_device_env(&paths.device_env)?;
    if matches!(paths.device_env, DeviceEnv::ArmadaCommand) {
        paths.device_env = DeviceEnv::Snapshot(device.clone());
    }
    let bottom = read_text(&paths.runtime.join(BOTTOM_ENV_FILE))?;
    let feed = read_text(&paths.runtime.join(FEED_FILE))?;
    observe(&device, bottom.as_deref(), feed.as_deref()).map_err(|err| format!("{err:?}"))
}

fn load_library(
    root: &Path,
    running: Selection,
    browsing: Selection,
    account: u32,
    mut images: ArtworkCache,
) -> Result<LibraryFrame, String> {
    let running = fill_name(root, running);
    let selection = if running == Selection::None {
        fill_name(root, browsing)
    } else {
        running.clone()
    };
    if let Selection::App { id, .. } = &selection {
        let cache = root.join("appcache/librarycache");
        let app = cache.join(id.to_string());
        let grid = (account != 0).then(|| root.join(format!("userdata/{account}/config/grid")));
        let custom = |kind: &'static str| {
            grid.iter().flat_map(move |dir| {
                ["png", "jpg", "jpeg"].map(|ext| dir.join(format!("{id}_{kind}.{ext}")))
            })
        };
        let hero = library_asset(custom("hero").chain([
            app.join("library_hero.jpg"),
            app.join("library_hero.png"),
            cache.join(format!("{id}_library_hero.jpg")),
        ]))
        .chain(
            std::iter::once_with(|| {
                logo::find_hashed(&app, &["library_hero.jpg", "library_hero.png"])
            })
            .flatten(),
        );
        let logo = library_asset(
            custom("logo").chain([app.join("logo.png"), cache.join(format!("{id}_logo.png"))]),
        )
        .chain(std::iter::once_with(|| logo::find_hashed(&app, &["logo.png"])).flatten());
        images.refresh(hero, logo);
    } else {
        images = ArtworkCache::default();
    }
    let art = if images.hero().is_some() {
        ArtPresence::Present
    } else {
        ArtPresence::Absent
    };
    Ok(LibraryFrame {
        running: match running {
            Selection::App { id, name } => Some((id, name)),
            Selection::None => None,
        },
        screen: artwork_screen(selection, art),
        images,
    })
}

fn fixture_selection(path: &Path) -> Result<Selection, String> {
    match read_text(path)? {
        Some(text) => parse_selection(&text).map_err(|err| format!("selection: {err:?}")),
        None => Ok(Selection::None),
    }
}

fn fill_name(root: &Path, selection: Selection) -> Selection {
    let Selection::App { id, name: None } = selection else {
        return selection;
    };
    let name = steam::library_dirs(root).into_iter().find_map(|dir| {
        let text = fs::read_to_string(dir.join(format!("appmanifest_{id}.acf"))).ok()?;
        parse_manifest_name(&text)
    });
    Selection::App { id, name }
}

fn library_asset(
    candidates: impl IntoIterator<Item = PathBuf>,
) -> impl Iterator<Item = (PathBuf, fs::Metadata)> {
    candidates.into_iter().filter_map(|path| {
        let metadata = path.metadata().ok()?;
        metadata.is_file().then_some((path, metadata))
    })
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
        let steam_proc = std::env::var_os("ARMADA_VIEW_STEAM_PROC").map(PathBuf::from);
        let steam_registry = std::env::var_os("ARMADA_VIEW_STEAM_REGISTRY")
            .map(PathBuf::from)
            .unwrap_or_else(|| steam_root.join("registry.vdf"));
        Self {
            device_env,
            runtime,
            selection,
            steam_root,
            steam_proc,
            steam_registry,
            steam_targets: std::env::var_os("ARMADA_VIEW_STEAM_TARGETS").map(PathBuf::from),
        }
    }
}

fn default_steam_root() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
        .join(".local/share/Steam")
}
