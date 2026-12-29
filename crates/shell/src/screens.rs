mod cooling;
mod drag;
mod lighting;
mod live;
mod profiles;
mod ui;

use live::Live;
use ui::Icon;

use crate::{
    style::{ACCENT, INK, MUTED, OUTLINE, PANEL, SEMIBOLD},
    Message,
};
use armada_control_client::{Client, Error, Method};
use armada_view_core::{ArtworkScreen, SecondaryState};
use iced::widget::{button, column, container, row, Space};
use iced::{alignment::Vertical, border, Element, Fill, Size, Task};
use serde_json::{json, Value};
use std::num::NonZeroU64;
use std::time::{Duration, Instant};

const LIGHT_WRITE_INTERVAL: Duration = Duration::from_millis(200);
const MIN_BOTTOM_BRIGHTNESS: u16 = 1;

const TIMEOUTS: [(u64, &str); 5] = [
    (15, "15 sec"),
    (30, "30 sec"),
    (60, "1 min"),
    (120, "2 min"),
    (300, "5 min"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Game,
    Power,
    Cooling,
    Input,
    Displays,
    System,
}

impl Group {
    const ALL: [(Self, &str, &str, Icon); 6] = [
        (
            Self::Game,
            "Game profiles",
            "Compatibility & launch",
            Icon::GameProfiles,
        ),
        (
            Self::Power,
            "Power profiles",
            "CPU & GPU limits",
            Icon::PowerProfiles,
        ),
        (Self::Cooling, "Cooling", "Fan curves & response", Icon::Fan),
        (
            Self::Input,
            "Input & lights",
            "Controller, gyro & RGB",
            Icon::Gamepad,
        ),
        (
            Self::Displays,
            "Displays",
            "Brightness & refresh",
            Icon::Display,
        ),
        (
            Self::System,
            "System",
            "Sleep, sharing & device",
            Icon::Sliders,
        ),
    ];

    fn title(self) -> &'static str {
        Self::ALL.iter().find(|item| item.0 == self).unwrap().1
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Home,
    Group(Group),
    Lighting,
    Fan,
    Ambient,
    Device,
    Calibration,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Home => "Settings",
            Self::Group(group) => group.title(),
            Self::Lighting => "Stick lighting",
            Self::Fan => "Fan curve",
            Self::Ambient => "Ambient mode",
            Self::Device => "Bottom display info",
            Self::Calibration => "Refresh calibration",
        }
    }
}

#[derive(Clone, Debug)]
pub enum Modal {
    Choices(Choices),
    Confirm(&'static str, &'static str, &'static str, Scalar, Value),
    Brightness,
    ChargingFan,
    PowerReset,
    FanCurves,
    FanOptions,
    FanExact,
    FanCopy,
    FanDelete,
    FanReview,
    FanDiscard(crate::navigation::Action),
}

#[derive(Clone, Debug)]
pub struct Choices {
    title: &'static str,
    current: Value,
    options: Vec<(Value, String)>,
    target: ChoiceTarget,
}

#[derive(Clone, Debug)]
enum ChoiceTarget {
    Scalar(Scalar),
    Game,
    Power(profiles::PowerEdit),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scalar {
    Ssh,
    Mtp,
    Sleep,
    SleepLogs,
    Swipe,
    Gyro,
    GyroOrientation,
    Controller,
    Desktop,
    ChargingPwm,
    BottomSession,
    BrightnessSync,
}

impl Scalar {
    fn method(self) -> Method {
        match self {
            Self::Ssh => Method::SetSshEnabled,
            Self::Mtp => Method::SetMtpEnabled,
            Self::Sleep => Method::SetSleepMode,
            Self::SleepLogs => Method::SetSleepLogsEnabled,
            Self::Swipe => Method::SetSwipeGesturesEnabled,
            Self::Gyro => Method::SetGyroEnabled,
            Self::GyroOrientation => Method::SetGyroOrientation,
            Self::Controller => Method::SetControllerType,
            Self::Desktop => Method::SetDesktopMode,
            Self::ChargingPwm => Method::SetChargingFanPwm,
            Self::BottomSession => Method::SetBottomScreenEnabled,
            Self::BrightnessSync => Method::SetBottomScreenBrightnessSync,
        }
    }

    fn path(self) -> &'static [&'static str] {
        match self {
            Self::Ssh => &["sshEnabled"],
            Self::Mtp => &["mtpEnabled"],
            Self::Sleep => &["sleepMode"],
            Self::SleepLogs => &["sleepLogsEnabled"],
            Self::Swipe => &["swipeGesturesEnabled"],
            Self::Gyro => &["gyro", "enabled"],
            Self::GyroOrientation => &["gyro", "orientation"],
            Self::Controller => &["controllerType"],
            Self::Desktop => &["desktopMode"],
            Self::ChargingPwm => &["chargingFanPwm"],
            Self::BottomSession => &["bottomScreenEnabled"],
            Self::BrightnessSync => &["bottomScreenBrightnessSync"],
        }
    }

    fn accepts(self, value: &Value) -> bool {
        match self {
            Self::ChargingPwm => value.as_u64().is_some_and(|n| n <= 255),
            Self::Sleep | Self::GyroOrientation | Self::Controller | Self::Desktop => {
                value.as_str().is_some_and(|s| !s.is_empty())
            }
            _ => value.is_boolean(),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Action {
    Open(Group),
    OpenLighting,
    OpenFan,
    OpenAmbient,
    OpenDevice,
    OpenCalibration,
    Reload,
    Dismiss,
    Show(Modal),
    Choose(Value),
    Set(Scalar, Value),
    PercentEdit(u16),
    PercentCommit,
    PercentCancel,
    BrightnessEdit(u16),
    BrightnessEnd,
    ResetPower,
    SetProfile(String),
    LightingEdit(lighting::Channel, u16),
    LightingCommit(lighting::Channel),
    LightingCancel(lighting::Channel),
    LightingToggle(bool),
    FanSelectCurve(String),
    FanSelectPoint(usize),
    FanKeyboard(bool),
    FanMove(usize, i16, u8),
    FanExactInput(usize, String),
    FanSetExact,
    FanAddPoint,
    FanRemovePoint,
    FanToggleStop,
    FanSet(cooling::FanField, u16),
    FanLowerFloor,
    FanName(String),
    FanCopy,
    FanDelete,
    FanResetPoints,
    FanSave,
    FanRevert,
    FanDiscard,
    Reapply,
    Reply(u64, Reply),
    ProbeReply(u64, Reply),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Job {
    Config,
    Fans,
    SaveFans,
    Lighting,
    SaveLighting,
    Brightness,
    Scalar(Scalar),
    SleepLogs,
    Games,
    Power,
    Calibration,
    Reapply,
}

impl Job {
    fn writes(self) -> bool {
        matches!(
            self,
            Self::SaveFans
                | Self::SaveLighting
                | Self::Brightness
                | Self::Scalar(_)
                | Self::Power
                | Self::Reapply
        )
    }
}

#[derive(Clone, Debug)]
pub struct Reply(Result<Value, String>, bool);

#[derive(Default)]
pub struct SettingsUi {
    page: Page,
    modal: Option<Modal>,
    config: Value,
    error: Option<String>,
    notice: Option<&'static str>,
    pending: Option<Job>,
    generation: u64,
    cooling: Option<cooling::Cooling>,
    lighting: Option<Live<lighting::Lighting>>,
    lighting_draft: Option<(lighting::Channel, lighting::Lighting)>,
    brightness: Option<Live<u16>>,
    brightness_preview: Option<u16>,
    light_write_at: Option<Instant>,
    percent: Option<u16>,
    profile: String,
    current_game: Option<profiles::CurrentGame>,
    game: Option<String>,
    games: Option<Value>,
    calibration: Option<Value>,
    locked: bool,
    session: u64,
    probe_pending: bool,
    probe_at: Option<Instant>,
}

impl SettingsUi {
    pub fn depth(&self) -> i8 {
        match self.page {
            Page::Home => 0,
            Page::Group(_) => 1,
            Page::Lighting | Page::Fan | Page::Ambient | Page::Device | Page::Calibration => 2,
        }
    }
    pub fn fullscreen(&self) -> bool {
        self.page == Page::Fan
    }
    pub fn footer(&self) -> Option<Element<'_, Message>> {
        self.fullscreen().then(|| cooling::footer(self)).flatten()
    }

    pub fn sync_game(&mut self, game: &ArtworkScreen, running: bool) {
        self.current_game = match game {
            ArtworkScreen::NoGame => None,
            ArtworkScreen::Shown { id, name } | ArtworkScreen::MissingArt { id, name } => {
                Some(profiles::CurrentGame {
                    id: id.to_string(),
                    name: crate::caption(id, name),
                    running,
                })
            }
        };
    }

    fn can_reapply(&self) -> bool {
        self.current_game.as_ref().is_some_and(|current| {
            current.running && self.game.as_ref().is_none_or(|game| *game == current.id)
        })
    }

    pub fn close(&mut self) {
        let generation = self.generation.wrapping_add(1);
        let session = self.session.wrapping_add(1);
        let current_game = self.current_game.take();
        *self = Self {
            generation,
            session,
            current_game,
            ..Default::default()
        };
    }

    pub fn interrupt(&mut self) {
        let draft = self.cooling.take().filter(cooling::Cooling::dirty);
        self.close();
        self.cooling = draft;
    }

    pub fn can_close(&mut self, destination: crate::navigation::Action) -> bool {
        if self.dismiss_brightness()
            || self.pending.is_some_and(Job::writes)
            || self.light_write_queued()
        {
            return false;
        }
        if self.modal.take().is_some() {
            self.percent = None;
            return false;
        }
        if self.cooling.as_ref().is_some_and(cooling::Cooling::dirty) {
            self.modal = Some(Modal::FanDiscard(destination));
            return false;
        }
        true
    }

    pub fn back(&mut self) {
        if self.dismiss_brightness()
            || self.pending.is_some_and(Job::writes)
            || self.light_write_queued()
        {
            return;
        }
        self.error = None;
        self.notice = None;
        self.percent = None;
        self.lighting_draft = None;
        if self.modal.take().is_some() {
            return;
        }
        self.page = match self.page {
            Page::Fan => {
                if let Some(state) = &mut self.cooling {
                    state.keyboard_edit = false;
                }
                Page::Group(Group::Cooling)
            }
            Page::Lighting => Page::Group(Group::Input),
            Page::Ambient | Page::Device | Page::Calibration => Page::Group(Group::Displays),
            Page::Group(Group::Cooling)
                if self.cooling.as_ref().is_some_and(cooling::Cooling::dirty) =>
            {
                self.modal = Some(Modal::FanDiscard(crate::navigation::Action::Back));
                return;
            }
            _ => Page::Home,
        };
    }

    fn busy(&self) -> bool {
        self.pending.is_some()
    }
    fn enabled(&self) -> bool {
        !self.busy() && !self.locked && !self.light_write_queued()
    }

    pub fn poll(&mut self) -> Task<Message> {
        let now = Instant::now();
        let write = self.flush_light();
        if self.busy() || self.probe_pending || self.probe_at.is_some_and(|at| at > now) {
            return write;
        }
        self.probe_pending = true;
        self.probe_at = Some(now + Duration::from_secs(3));
        let session = self.session;
        Task::perform(
            rpc(|client| client.call(Method::GetCurrentTemp, Vec::new())),
            move |reply| ui::msg(Action::ProbeReply(session, reply)),
        )
    }

    fn dismiss_brightness(&mut self) -> bool {
        if matches!(self.modal, Some(Modal::Brightness)) {
            self.modal = None;
            self.brightness_preview = None;
            true
        } else {
            false
        }
    }

    fn bottom_brightness_available(&self) -> bool {
        self.flag("bottomScreenBrightnessSupported") && self.flag("bottomScreenActive")
    }

    fn bottom_brightness(&self) -> Option<u16> {
        if !self.bottom_brightness_available() || self.flag("bottomScreenBrightnessSync") {
            return None;
        }
        brightness_value(&self.config["bottomScreenBrightness"])
    }

    fn charging_fan_pwm(&self) -> Option<u8> {
        self.flag("chargingFanSupported")
            .then(|| self.scalar(Scalar::ChargingPwm).as_u64())
            .flatten()
            .and_then(|pwm| u8::try_from(pwm).ok())
    }

    fn light_write_queued(&self) -> bool {
        self.brightness.as_ref().is_some_and(Live::queued)
            || self.lighting.as_ref().is_some_and(Live::queued)
    }

    fn flush_light(&mut self) -> Task<Message> {
        let now = Instant::now();
        if self.busy() || self.locked || self.light_write_at.is_some_and(|at| at > now) {
            return Task::none();
        }
        let (job, method, args) =
            if let Some(value) = self.brightness.as_mut().and_then(Live::start) {
                (
                    Job::Brightness,
                    Method::SetBottomScreenBrightness,
                    vec![json!(value)],
                )
            } else if let Some(value) = self.lighting.as_mut().and_then(Live::start) {
                (Job::SaveLighting, Method::SetRgb, value.args())
            } else {
                return Task::none();
            };
        self.light_write_at = Some(now + LIGHT_WRITE_INTERVAL);
        self.send(job, method, args)
    }

    fn enter_lock(&mut self) {
        if !self.locked {
            self.close();
            self.locked = true;
            self.probe_at = Some(Instant::now() + Duration::from_secs(3));
        }
    }

    fn read(&mut self, job: Job, method: Method) -> Task<Message> {
        self.request(job, move |client| client.call(method, Vec::new()))
    }

    fn request(
        &mut self,
        job: Job,
        operation: impl FnOnce(Client) -> Result<Value, Error> + Send + 'static,
    ) -> Task<Message> {
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        self.pending = Some(job);
        self.error = None;
        Task::perform(rpc(operation), move |reply| {
            ui::msg(Action::Reply(generation, reply))
        })
    }

    fn send(&mut self, job: Job, method: Method, args: Vec<Value>) -> Task<Message> {
        self.request(job, move |client| client.call(method, args))
    }

    fn load(&mut self) -> Task<Message> {
        if self.busy() {
            return Task::none();
        }
        if self.page == Page::Group(Group::Game) && self.games.is_none() {
            return self.request(Job::Games, |_| Ok(profiles::installed_games()));
        }
        if self.page == Page::Group(Group::Displays)
            || (self.config.is_null()
                && !matches!(self.page, Page::Home | Page::Ambient | Page::Device))
        {
            return self.read(Job::Config, Method::GetConfig);
        }
        self.load_detail()
    }

    fn load_detail(&mut self) -> Task<Message> {
        match self.page {
            Page::Group(Group::Cooling) | Page::Fan if self.cooling.is_none() => {
                self.read(Job::Fans, Method::GetFansState)
            }
            Page::Group(Group::System) if self.config.get("sleepLogsEnabled").is_none() => {
                self.read(Job::SleepLogs, Method::GetSleepLogsEnabled)
            }
            Page::Lighting if self.lighting.is_none() => self.read(Job::Lighting, Method::GetRgb),
            Page::Calibration if self.calibration.is_none() => {
                self.request(Job::Calibration, |client| {
                    let mut calibration = client.call(Method::GetPanelCalibration, Vec::new())?;
                    if calibration.get("supported") == Some(&Value::Bool(true)) {
                        calibration["measured"] = client.call(Method::GetPanelRate, Vec::new())?;
                    }
                    Ok(calibration)
                })
            }
            _ => Task::none(),
        }
    }

    fn apply_reply(&mut self, generation: u64, Reply(result, locked): Reply) -> Task<Message> {
        if self.generation != generation {
            return Task::none();
        }
        let Some(job) = self.pending.take() else {
            return Task::none();
        };
        if locked {
            self.enter_lock();
            return Task::none();
        }
        match job {
            Job::Brightness => {
                let applied = result.ok().as_ref().and_then(brightness_value);
                if let Some(value) = applied {
                    self.config["bottomScreenBrightness"] = json!(value);
                } else {
                    self.brightness_preview = None;
                }
                if let Some(editor) = &mut self.brightness {
                    editor.finish(applied);
                }
                return self.flush_light();
            }
            Job::SaveLighting => {
                let applied = result.and_then(lighting::Lighting::parse).ok();
                if applied.is_none() {
                    self.lighting_draft = None;
                }
                if let Some(editor) = &mut self.lighting {
                    editor.finish(applied);
                }
                return self.flush_light();
            }
            _ => {}
        }
        let result = result.and_then(|value| match job {
            Job::Config | Job::Power => {
                if value.is_object()
                    && (job != Job::Power || value["power"]["profiles"].is_object())
                {
                    let sleep_logs = self.config.get("sleepLogsEnabled").cloned();
                    self.config = value;
                    if let Some(sleep_logs) = sleep_logs {
                        self.config["sleepLogsEnabled"] = sleep_logs;
                    }
                    self.locked = false;
                    if job == Job::Power {
                        self.cooling = None;
                        self.modal = None;
                        self.notice = Some("Power profile saved.");
                    }
                    Ok(())
                } else {
                    Err("Armada Control did not return its configuration.".into())
                }
            }
            Job::Fans | Job::SaveFans => {
                let updated = cooling::Cooling::parse(value, self.cooling.as_ref())?;
                if job == Job::SaveFans {
                    if self.config["power"].is_object() {
                        self.config["power"]["fan_curves"] = updated.curves_value();
                    }
                    self.modal = None;
                    self.notice = Some("Cooling changes saved.");
                }
                self.cooling = Some(updated);
                Ok(())
            }
            Job::Lighting => {
                self.lighting = Some(Live::new(lighting::Lighting::parse(value)?));
                Ok(())
            }
            Job::Brightness | Job::SaveLighting => unreachable!(),
            Job::Scalar(scalar) => {
                if scalar.accepts(&value) {
                    let Some((last, parents)) = scalar.path().split_last() else {
                        unreachable!()
                    };
                    let mut target = &mut self.config;
                    for &key in parents {
                        target = &mut target[key];
                    }
                    target[*last] = value;
                    self.modal = None;
                    Ok(())
                } else {
                    Err("Armada Control did not confirm the changed value.".into())
                }
            }
            Job::SleepLogs => {
                if value.is_boolean() {
                    self.config["sleepLogsEnabled"] = value;
                    Ok(())
                } else {
                    Err("Sleep logging state is unavailable.".into())
                }
            }
            Job::Games => {
                self.games = Some(value);
                Ok(())
            }
            Job::Calibration => {
                self.calibration = Some(value);
                Ok(())
            }
            Job::Reapply => {
                if value["pids"].as_u64().is_some_and(|count| count > 0) {
                    self.notice = Some("Performance settings reapplied.");
                    Ok(())
                } else {
                    Err("Armada Control did not find a running process to update.".into())
                }
            }
        });
        if let Err(error) = result {
            if job == Job::Games {
                self.games = Some(Value::Null);
            }
            self.error = Some(error);
            return Task::none();
        }
        if job == Job::Config {
            return self.load_detail();
        }
        if job == Job::Games {
            return self.load();
        }
        if job == Job::Scalar(Scalar::BrightnessSync) {
            return self.read(Job::Config, Method::GetConfig);
        }
        Task::none()
    }

    pub fn update(&mut self, action: Action) -> Task<Message> {
        match action {
            Action::Reply(generation, reply) => return self.apply_reply(generation, reply),
            Action::ProbeReply(session, Reply(result, locked)) => {
                if session == self.session {
                    self.probe_pending = false;
                    if locked {
                        self.enter_lock();
                    } else if let Ok(value) = result {
                        self.locked = false;
                        if let Some(cooling) = &mut self.cooling {
                            cooling.update_temp(&value);
                        }
                    }
                }
                return Task::none();
            }
            _ => {}
        }
        if self.locked {
            return Task::none();
        }
        match action {
            Action::Dismiss if self.dismiss_brightness() => return self.flush_light(),
            Action::BrightnessEdit(value) => return self.edit_brightness(value),
            Action::BrightnessEnd => {
                self.brightness_preview = None;
                return self.flush_light();
            }
            Action::LightingEdit(..)
            | Action::LightingCancel(_)
            | Action::LightingCommit(_)
            | Action::LightingToggle(_) => return self.edit_lighting(action),
            _ => {}
        }
        if self.pending.is_some_and(Job::writes) || self.light_write_queued() {
            return Task::none();
        }
        if self.busy()
            && !matches!(
                action,
                Action::Dismiss | Action::OpenAmbient | Action::OpenDevice | Action::Open(_)
            )
        {
            return Task::none();
        }
        self.error = None;
        self.notice = None;
        match action {
            Action::Open(group) => {
                if group == Group::Game {
                    self.games = None;
                }
                self.page = Page::Group(group);
                return self.load();
            }
            Action::OpenLighting => {
                self.page = Page::Lighting;
                return self.load();
            }
            Action::OpenFan => {
                self.modal = None;
                self.page = Page::Fan;
                if let Some(state) = &mut self.cooling {
                    state.sync_point();
                }
            }
            Action::OpenAmbient => self.page = Page::Ambient,
            Action::OpenDevice => self.page = Page::Device,
            Action::OpenCalibration => {
                self.page = Page::Calibration;
                return self.load();
            }
            Action::Reload => {
                return self.load();
            }
            Action::Dismiss => {
                self.modal = None;
                self.percent = None;
            }
            Action::Show(modal) => {
                self.percent = None;
                if matches!(modal, Modal::Brightness) {
                    let Some(value) = self.bottom_brightness() else {
                        return Task::none();
                    };
                    self.brightness = Some(Live::new(value));
                    self.brightness_preview = None;
                }
                if let Some(fans) = &mut self.cooling {
                    match modal {
                        Modal::FanExact => fans.sync_point(),
                        Modal::FanCopy => fans.suggest_name(),
                        _ => {}
                    }
                }
                self.modal = Some(modal);
            }
            Action::Choose(value) => {
                let Some(Modal::Choices(choices)) = self.modal.take() else {
                    return Task::none();
                };
                if !choices.options.iter().any(|(option, _)| option == &value) {
                    return Task::none();
                }
                match choices.target {
                    ChoiceTarget::Game => self.game = value.as_str().map(str::to_owned),
                    ChoiceTarget::Scalar(scalar) => return self.set_scalar(scalar, value),
                    ChoiceTarget::Power(edit) => return self.write_power(edit, value),
                }
            }
            Action::Set(scalar, value) => return self.set_scalar(scalar, value),
            Action::PercentEdit(value) => self.percent = Some(value.min(100)),
            Action::PercentCancel => self.percent = None,
            Action::PercentCommit => {
                if let (Some(Modal::ChargingFan), Some(percent)) =
                    (&self.modal, self.percent.take())
                {
                    return self.set_scalar(Scalar::ChargingPwm, json!((percent * 255 + 50) / 100));
                }
            }
            Action::ResetPower => return self.write_power(profiles::PowerEdit::Reset, Value::Null),
            Action::SetProfile(key) => self.profile = key,
            Action::FanSelectCurve(key) => {
                if let Some(fans) = &mut self.cooling {
                    fans.select(key);
                }
                self.modal = None;
            }
            Action::FanSelectPoint(point) => {
                if let Some(fans) = &mut self.cooling {
                    fans.point = point;
                    fans.sync_point();
                }
            }
            Action::FanKeyboard(active) => {
                if let Some(fans) = &mut self.cooling {
                    fans.keyboard_edit = active;
                }
            }
            Action::FanMove(i, temp, pwm) => {
                if let Some(fans) = &mut self.cooling {
                    fans.move_point(i, temp, pwm);
                }
            }
            Action::FanExactInput(i, value) => {
                if let Some(field) = self.cooling.as_mut().and_then(|fans| fans.exact.get_mut(i)) {
                    *field = value;
                }
            }
            Action::FanSetExact => {
                if let Some(fans) = &mut self.cooling {
                    match fans.set_exact() {
                        Ok(()) => self.modal = None,
                        Err(error) => self.error = Some(error.into()),
                    }
                }
            }
            Action::FanAddPoint => {
                if let Some(fans) = &mut self.cooling {
                    fans.add_point();
                }
            }
            Action::FanRemovePoint => {
                if let Some(fans) = &mut self.cooling {
                    fans.remove_point();
                }
            }
            Action::FanToggleStop => {
                if let Some(fans) = &mut self.cooling {
                    fans.toggle_stop();
                }
            }
            Action::FanSet(field, value) => {
                if let Some(fans) = &mut self.cooling {
                    fans.set_field(field, value);
                }
            }
            Action::FanLowerFloor => {
                if let Some(fans) = &mut self.cooling {
                    fans.lower_floor();
                }
            }
            Action::FanName(name) => {
                if let Some(fans) = &mut self.cooling {
                    fans.name = name;
                }
            }
            Action::FanCopy => {
                if let Some(fans) = &mut self.cooling {
                    match fans.copy() {
                        Ok(()) => self.modal = None,
                        Err(error) => self.error = Some(error.into()),
                    }
                }
            }
            Action::FanDelete => {
                if let Some(fans) = &mut self.cooling {
                    fans.delete();
                }
                self.modal = None;
            }
            Action::FanResetPoints => {
                if let Some(fans) = &mut self.cooling {
                    fans.reset_points();
                }
            }
            Action::FanSave => {
                if let Some(fans) = self.cooling.as_ref().filter(|fans| fans.dirty()) {
                    let changes = fans.changes();
                    return self.request(Job::SaveFans, move |client| changes.save(client));
                }
            }
            Action::FanRevert | Action::FanDiscard => {
                if let Some(fans) = &mut self.cooling {
                    fans.revert();
                }
                if matches!(action, Action::FanDiscard) {
                    if let Some(Modal::FanDiscard(destination)) = self.modal.take() {
                        return Task::done(Message::Navigate(destination));
                    }
                }
                self.modal = None;
            }
            Action::Reapply => {
                if self.can_reapply() {
                    return self.read(Job::Reapply, Method::ReapplyPerf);
                }
            }
            Action::Reply(..)
            | Action::ProbeReply(..)
            | Action::BrightnessEdit(_)
            | Action::BrightnessEnd
            | Action::LightingEdit(..)
            | Action::LightingCancel(_)
            | Action::LightingCommit(_)
            | Action::LightingToggle(_) => unreachable!(),
        }
        Task::none()
    }

    fn edit_brightness(&mut self, value: u16) -> Task<Message> {
        if !matches!(self.modal, Some(Modal::Brightness))
            || self.bottom_brightness().is_none()
            || !(MIN_BOTTOM_BRIGHTNESS..=100).contains(&value)
        {
            return Task::none();
        }
        if let Some(editor) = &mut self.brightness {
            if self.brightness_preview != Some(value) {
                self.brightness_preview = Some(value);
                editor.edit(value);
            }
        }
        self.flush_light()
    }

    fn edit_lighting(&mut self, action: Action) -> Task<Message> {
        if self.page != Page::Lighting || self.modal.is_some() {
            return Task::none();
        }
        let Some(editor) = &mut self.lighting else {
            return Task::none();
        };
        match action {
            Action::LightingEdit(channel, value) if editor.value().enabled() => {
                let (active, draft) = self
                    .lighting_draft
                    .get_or_insert_with(|| (channel, editor.value().clone()));
                if *active == channel {
                    draft.set(channel, value);
                }
            }
            Action::LightingCommit(channel) | Action::LightingCancel(channel) => {
                if self
                    .lighting_draft
                    .as_ref()
                    .is_some_and(|(active, _)| *active == channel)
                {
                    let (_, draft) = self.lighting_draft.take().unwrap();
                    if matches!(action, Action::LightingCommit(_)) {
                        editor.edit(draft);
                    }
                }
            }
            Action::LightingToggle(power) => {
                self.lighting_draft = None;
                let mut value = editor.value().clone();
                value.toggle(power);
                editor.edit(value);
            }
            _ => {}
        }
        self.flush_light()
    }

    fn set_scalar(&mut self, scalar: Scalar, value: Value) -> Task<Message> {
        if !self.enabled()
            || !scalar.accepts(&value)
            || (scalar == Scalar::BrightnessSync && !self.bottom_brightness_available())
            || (scalar == Scalar::ChargingPwm && self.charging_fan_pwm().is_none())
        {
            return Task::none();
        }
        self.send(Job::Scalar(scalar), scalar.method(), vec![value])
    }

    fn scalar(&self, scalar: Scalar) -> &Value {
        scalar
            .path()
            .iter()
            .fold(&self.config, |value, key| &value[*key])
    }

    fn flag(&self, field: &str) -> bool {
        self.config[field].as_bool().unwrap_or(false)
    }

    fn scalar_toggle<'a>(
        &self,
        symbol: Icon,
        title: &'a str,
        scalar: Scalar,
    ) -> Option<ui::Ui<'a>> {
        let state = self.scalar(scalar).as_bool()?;
        Some(ui::toggle(
            symbol,
            title,
            state,
            self.enabled().then_some(Action::Set(scalar, json!(!state))),
        ))
    }

    fn scalar_choice(
        &self,
        symbol: Icon,
        title: &'static str,
        scalar: Scalar,
        choices: Vec<(Value, String)>,
    ) -> ui::Ui<'static> {
        self.choice(
            symbol,
            title,
            self.scalar(scalar).clone(),
            choices,
            ChoiceTarget::Scalar(scalar),
        )
    }

    fn choice(
        &self,
        symbol: Icon,
        title: &'static str,
        current: Value,
        options: Vec<(Value, String)>,
        target: ChoiceTarget,
    ) -> ui::Ui<'static> {
        let summary = options
            .iter()
            .find(|(value, _)| value == &current)
            .map(|(_, label)| label.clone())
            .or_else(|| current.as_str().map(str::to_owned))
            .filter(|label| !label.is_empty())
            .unwrap_or_else(|| "Unavailable".into());
        ui::entry(
            symbol,
            title,
            summary,
            (self.enabled() && !options.is_empty()).then_some(Action::Show(Modal::Choices(
                Choices {
                    title,
                    current,
                    options,
                    target,
                },
            ))),
        )
    }

    fn write_power(&mut self, edit: profiles::PowerEdit, value: Value) -> Task<Message> {
        let Some(profile) =
            profiles::selected_profile(&self.config, &self.profile).map(str::to_owned)
        else {
            return Task::none();
        };
        self.request(Job::Power, move |client| {
            let fresh = client.call(Method::GetConfig, Vec::new())?;
            let data = profiles::patch_power_profile(&fresh, &profile, edit, value)
                .map_err(|message| Error::Failed(message.into()))?;
            client.call(Method::SavePowerProfile, vec![json!(profile), data])
        })
    }

    pub fn view<'a>(
        &'a self,
        host: &'a SecondaryState,
        window_size: Size,
        ambient_seconds: NonZeroU64,
        error: Option<&'static str>,
    ) -> Element<'a, Message> {
        let body = if self.locked {
            ui::empty(
                "Steam is locked",
                "Unlock Steam on the main screen to use Settings.",
            )
        } else if let Some(modal) = &self.modal {
            self.modal_view(modal)
        } else {
            match self.page {
                Page::Home => self.home(),
                Page::Group(Group::Game) => profiles::game(self),
                Page::Group(Group::Power) => profiles::power(self),
                Page::Group(Group::Cooling) => cooling::view(self),
                Page::Group(Group::Input) => self.input(),
                Page::Group(Group::Displays) => self.displays(),
                Page::Group(Group::System) => self.system(),
                Page::Fan => cooling::graph(self),
                Page::Lighting => lighting::view(self),
                Page::Ambient => ambient(ambient_seconds, error),
                Page::Device => device(host, window_size),
                Page::Calibration => self.calibration_view(),
            }
        };
        let mut content = column![]
            .spacing(if self.page == Page::Home { 42 } else { 19 })
            .width(Fill)
            .height(Fill);
        if !self.fullscreen() && self.modal.is_none() {
            content = content.push(ui::heading(self.page.title()));
        }
        if let Some(error) = &self.error {
            content = content.push(ui::alert(error));
        }
        if let Some(notice) = self.notice {
            content = content.push(ui::note(notice));
        }
        content.push(body).into()
    }

    fn home(&self) -> ui::Ui<'_> {
        column(Group::ALL.chunks(2).map(|pair| {
            row(pair.iter().map(|&(group, label, detail, symbol)| {
                button(
                    container(
                        row![
                            ui::icon(symbol, 51),
                            column![ui::label(label).size(38), ui::muted(detail).size(29)]
                                .spacing(10)
                        ]
                        .spacing(28)
                        .align_y(Vertical::Center),
                    )
                    .center_y(Fill),
                )
                .style(|_, status| {
                    let mut style = ui::button_style(status, false, true);
                    style.border = border::rounded(28);
                    style
                })
                .width(Fill)
                .height(190)
                .padding([0, 30])
                .on_press(ui::msg(Action::Open(group)))
                .into()
            }))
            .spacing(22)
            .into()
        }))
        .spacing(20)
        .width(Fill)
        .into()
    }

    fn unavailable(&self) -> ui::Ui<'_> {
        if self.busy() {
            ui::muted("Reading device settings…").into()
        } else if self.config.is_null() {
            column![
                ui::empty(
                    "Device controls unavailable",
                    "An Armada Control connection is needed to read or change these settings."
                ),
                ui::action("Try again", Some(Action::Reload))
            ]
            .spacing(16)
            .into()
        } else {
            ui::empty(
                "No supported controls",
                "The device did not report controls for this group.",
            )
        }
    }

    fn input(&self) -> ui::Ui<'_> {
        if self.config.is_null() {
            return self.unavailable();
        }
        let mut body = column![];
        let targets = options(&self.config["controllerTypes"]);
        if !targets.is_empty() {
            body = body.push(self.scalar_choice(
                Icon::Gamepad,
                "Controller emulation",
                Scalar::Controller,
                targets,
            ));
        }
        body = body.push(ui::entry(
            Icon::Aim,
            "Controller calibration",
            "Open Armada Control on the main screen",
            None,
        ));
        if self.config["gyro"]["supported"] == Value::Bool(true) {
            if let Some(toggle) = self.scalar_toggle(Icon::Gyro, "Gyro", Scalar::Gyro) {
                body = body.push(toggle);
            }
            if self.scalar(Scalar::Gyro) == &Value::Bool(true) {
                body = body.push(self.scalar_choice(
                    Icon::Gyro,
                    "Gyro orientation",
                    Scalar::GyroOrientation,
                    named(&[
                        ("default", "Default"),
                        ("pitch-roll", "Reverse pitch & roll"),
                        ("pitch-yaw", "Reverse pitch & yaw"),
                        ("roll-yaw", "Reverse roll & yaw"),
                    ]),
                ));
            }
        }
        if let Some(toggle) =
            self.scalar_toggle(Icon::Swipe, "Steam edge-swipe gestures", Scalar::Swipe)
        {
            body = body.push(toggle);
        }
        if self.flag("rgbSupported") {
            body = body.push(ui::entry(
                Icon::Lighting,
                "Stick lighting",
                "Hue, saturation & brightness",
                self.enabled().then_some(Action::OpenLighting),
            ));
        }
        ui::list(body.spacing(6))
    }

    fn displays(&self) -> ui::Ui<'_> {
        let mut body = column![];
        if let Some(level) = self.bottom_brightness() {
            body = body.push(ui::entry(
                Icon::Sun,
                "Bottom display brightness",
                format!("{level}%"),
                self.enabled().then_some(Action::Show(Modal::Brightness)),
            ));
        }
        body = body
            .push(ui::entry(
                Icon::Moon,
                "Ambient mode",
                "Inactivity timeout & wake preview",
                Some(Action::OpenAmbient),
            ))
            .push(ui::entry(
                Icon::Display,
                "Bottom display info",
                "Device, connector & touch",
                Some(Action::OpenDevice),
            ));
        if self.flag("bottomScreenSupported") {
            if let Some(enabled) = self.scalar(Scalar::BottomSession).as_bool() {
                let (title, description, confirm) = if enabled {
                    (
                        "Turn off Armada View?",
                        "Save your work first. This closes the apps on this screen. To turn it back on, open Armada Control on the main screen.",
                        "Turn off",
                    )
                } else {
                    (
                        "Turn on Armada View?",
                        "Armada View will start on this screen in Game Mode.",
                        "Turn on",
                    )
                };
                body = body.push(ui::toggle(
                    Icon::Window,
                    "Armada View in Game Mode",
                    enabled,
                    self.enabled().then_some(Action::Show(Modal::Confirm(
                        title,
                        description,
                        confirm,
                        Scalar::BottomSession,
                        json!(!enabled),
                    ))),
                ));
            }
        }
        if !self.config.is_null() {
            if self.bottom_brightness_available() {
                if let Some(toggle) = self.scalar_toggle(
                    Icon::Sun,
                    "Sync bottom brightness with Steam",
                    Scalar::BrightnessSync,
                ) {
                    body = body.push(toggle);
                }
            }
            body = body.push(ui::entry(
                Icon::Gauge,
                "Refresh calibration",
                "Check panel support",
                self.enabled().then_some(Action::OpenCalibration),
            ));
        } else {
            body = body.push(self.unavailable());
        }
        ui::list(body.spacing(8))
    }

    fn calibration_view(&self) -> ui::Ui<'_> {
        let Some(value) = &self.calibration else {
            return self.unavailable();
        };
        if value["supported"] != Value::Bool(true) {
            return ui::empty(
                "Refresh calibration unavailable",
                "This panel does not report refresh calibration support.",
            );
        }
        let measured = &value["measured"];
        let hz = measured["hz"]
            .as_f64()
            .map_or_else(|| "Unavailable".into(), |hz| format!("{hz:.3} Hz"));
        let offset = measured["attr"]
            .as_str()
            .and_then(|attr| value["live"][attr].as_i64())
            .map_or_else(|| "Unavailable".into(), |offset| format!("{offset:+}"));
        column![
            ui::entry(Icon::Gauge, "Measured refresh", hz, None),
            ui::entry(Icon::Sliders, "Live panel offset", offset, None),
            ui::note(
                "Use Armada Control on the main screen to adjust, save, or restore calibration."
            )
        ]
        .spacing(12)
        .into()
    }

    fn system(&self) -> ui::Ui<'_> {
        if self.config.is_null() {
            return self.unavailable();
        }
        let mut body = column![ui::section(Icon::Moon, "SLEEP & DOWNLOADS")];
        let sleep = options(&self.config["sleepModes"]);
        if !sleep.is_empty() {
            body = body.push(self.scalar_choice(Icon::Moon, "Sleep mode", Scalar::Sleep, sleep));
        }
        body = body
            .push(ui::entry(
                Icon::Download,
                "Download while asleep",
                "Managed by Steam",
                None,
            ))
            .push(ui::section(Icon::Usb, "CONNECTIONS"));
        if let Some(toggle) = self.scalar_toggle(Icon::Terminal, "SSH", Scalar::Ssh) {
            body = body.push(toggle);
        }
        if let Some(state) = self.scalar(Scalar::Mtp).as_bool() {
            let press = if state {
                Action::Set(Scalar::Mtp, json!(false))
            } else {
                Action::Show(Modal::Confirm(
                    "Enable USB file transfer?",
                    "USB file transfer stays active until shutdown or until you turn it off here.",
                    "Enable file transfer",
                    Scalar::Mtp,
                    json!(true),
                ))
            };
            body = body.push(ui::toggle(
                Icon::Usb,
                "USB file transfer",
                state,
                self.enabled().then_some(press),
            ));
        }
        let desktop = options(&self.config["desktopModes"]);
        if desktop.len() > 1 {
            body = body.push(self.scalar_choice(
                Icon::Window,
                "Desktop mode",
                Scalar::Desktop,
                desktop,
            ));
        }
        body = body.push(ui::section(Icon::File, "DIAGNOSTICS"));
        if let Some(toggle) = self.scalar_toggle(Icon::File, "Sleep logs", Scalar::SleepLogs) {
            body = body.push(toggle);
        }
        body = body
            .push(ui::entry(
                Icon::Window,
                "Armada View",
                env!("CARGO_PKG_VERSION"),
                None,
            ))
            .push(ui::entry(
                Icon::Layers,
                "OS version",
                version(&self.config, "osVersion"),
                None,
            ))
            .push(ui::entry(
                Icon::Cpu,
                "ABL version",
                version(&self.config, "ablVersion"),
                None,
            ));
        ui::list(body.spacing(9))
    }

    fn modal_view<'a>(&'a self, modal: &'a Modal) -> ui::Ui<'a> {
        match modal {
            Modal::Choices(choices) => ui::modal(choices.title, ui::list(column(choices.options.iter().map(|(value, name)| {
                ui::entry(Icon::Radio(value == &choices.current), name, "", Some(Action::Choose(value.clone())))
            })))),
            Modal::Confirm(title, description, button, scalar, value) => ui::modal(*title, column![ui::muted(*description),
                ui::action(*button, self.enabled().then_some(Action::Set(*scalar, value.clone())))].spacing(18).into()),
            Modal::Brightness => self.brightness_view(),
            Modal::ChargingFan => {
                let confirmed = self.scalar(Scalar::ChargingPwm).as_u64().unwrap_or(0);
                let value = self.percent.unwrap_or_else(|| cooling::pwm_percent(confirmed as u8));
                ui::modal("Minimum charging fan speed", column![ui::label(format!("{value}%")), ui::Ui::from(drag::Rail {
                    value, low: 0, high: 100, track: drag::solid_gradient(), enabled: self.enabled(),
                    change: Action::PercentEdit, release: Some(Action::PercentCommit), cancel: Some(Action::PercentCancel),
                })].spacing(20).into())
            }
            Modal::PowerReset => ui::modal("Reset this power profile?", column![
                ui::muted("Restore factory settings and remove frequency overrides for the selected profile. Other profiles are not changed."),
                ui::action("Reset profile", self.enabled().then_some(Action::ResetPower))].spacing(18).into()),
            Modal::FanDiscard(_) => ui::modal("Discard cooling draft?", column![ui::muted("Your changes have not been saved. Cancel to keep editing."),
                ui::action("Discard draft", Some(Action::FanDiscard))].spacing(18).into()),
            _ => cooling::modal(self, modal),
        }
    }

    fn brightness_view(&self) -> ui::Ui<'_> {
        let Some(editor) = &self.brightness else {
            return self.unavailable();
        };
        let value = self.brightness_preview.unwrap_or(*editor.value());
        ui::editor(
            "Bottom display brightness",
            column![
                ui::label(format!("{value}%")),
                ui::Ui::from(drag::Rail {
                    value,
                    low: MIN_BOTTOM_BRIGHTNESS,
                    high: 100,
                    track: drag::solid_gradient(),
                    enabled: true,
                    change: Action::BrightnessEdit,
                    release: Some(Action::BrightnessEnd),
                    cancel: Some(Action::BrightnessEnd),
                }),
                ui::rail_error(
                    editor.failed,
                    "Could not change brightness. Restored the last confirmed level."
                )
            ]
            .spacing(12)
            .into(),
        )
    }
}

fn brightness_value(value: &Value) -> Option<u16> {
    value.as_u64().filter(|&n| n <= 100).map(|n| n as u16)
}

async fn rpc(operation: impl FnOnce(Client) -> Result<Value, Error> + Send + 'static) -> Reply {
    tokio::task::spawn_blocking(move || {
        let client = std::env::var_os("ARMADA_VIEW_CONTROL_SOCKET")
            .filter(|path| !path.is_empty())
            .map_or_else(Client::system, Client::at);
        match operation(client) {
            Ok(value) => Reply(Ok(value), false),
            Err(error) => Reply(Err(error.to_string()), matches!(error, Error::Locked(_))),
        }
    })
    .await
    .unwrap_or_else(|_| {
        Reply(
            Err("The Armada Control request could not finish.".into()),
            false,
        )
    })
}

fn named(choices: &[(&str, &str)]) -> Vec<(Value, String)> {
    choices
        .iter()
        .map(|(value, label)| (json!(value), (*label).into()))
        .collect()
}

fn options(value: &Value) -> Vec<(Value, String)> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|choice| {
            let data = choice["data"].as_str()?;
            Some((
                json!(data),
                choice["label"].as_str().unwrap_or(data).to_owned(),
            ))
        })
        .collect()
}

fn version<'a>(config: &'a Value, key: &str) -> &'a str {
    config[key]
        .as_str()
        .filter(|value| !value.is_empty())
        .unwrap_or("Unknown")
}

fn ambient(seconds: NonZeroU64, error: Option<&'static str>) -> ui::Ui<'static> {
    let current = TIMEOUTS
        .iter()
        .find(|(duration, _)| *duration == seconds.get())
        .map_or_else(
            || format!("{} sec", seconds.get()),
            |(_, label)| (*label).to_owned(),
        );
    let controls = row(TIMEOUTS.into_iter().map(|(value, label)| {
        ui::push(
            label,
            NonZeroU64::new(value).map(Message::SetAmbientTimeout),
            value == seconds.get(),
        )
    }))
    .spacing(14);
    let mut body = column![
        row![
            ui::row_label(Icon::Moon, "Inactivity timeout"),
            Space::with_width(Fill),
            ui::muted(current)
        ],
        ui::muted("Dim the bottom display after this much time without input."),
        controls,
        ui::push("Preview ambient wake", Some(Message::PreviewAmbient), false),
        ui::note("Tap anywhere to wake the display. That tap does not open Controls."),
    ]
    .spacing(23);
    if let Some(error) = error {
        body = body.push(ui::alert(error));
    }
    ui::list(body)
}

fn device(host: &SecondaryState, size: Size) -> ui::Ui<'_> {
    column![
        ui::entry(Icon::Gamepad, "Device", host.name.as_str(), None),
        ui::entry(
            Icon::Display,
            "Connector",
            host.panel.connector.as_str(),
            None
        ),
        ui::entry(
            Icon::Touch,
            "Touchscreen",
            host.panel.touchscreen.as_str(),
            None
        ),
        ui::entry(
            Icon::Window,
            "Window size",
            format!("{:.0} × {:.0} px", size.width, size.height),
            None
        ),
    ]
    .spacing(8)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brightness_sync_hides_manual_edits_and_restores_the_reported_level() {
        let mut settings = SettingsUi {
            page: Page::Group(Group::Displays),
            config: json!({
                "bottomScreenBrightnessSupported": true,
                "bottomScreenActive": true,
                "bottomScreenBrightnessSync": true,
                "bottomScreenBrightness": 65
            }),
            ..SettingsUi::default()
        };
        let _ = settings.update(Action::Show(Modal::Brightness));
        let _ = settings.update(Action::BrightnessEdit(44));
        assert!(settings.modal.is_none());
        assert!(!settings.light_write_queued());

        let _ = settings.update(Action::Set(Scalar::BrightnessSync, json!(false)));
        let _ = settings.apply_reply(settings.generation, Reply(Ok(json!(false)), false));
        let mut restored = settings.config.clone();
        restored["bottomScreenBrightness"] = json!(58);
        let _ = settings.apply_reply(settings.generation, Reply(Ok(restored), false));
        let _ = settings.update(Action::Show(Modal::Brightness));
        assert_eq!(settings.bottom_brightness(), Some(58));
        assert_eq!(*settings.brightness.as_ref().unwrap().value(), 58);

        let _ = settings.update(Action::BrightnessEdit(44));
        let _ = settings.apply_reply(
            settings.generation,
            Reply(Err("Brightness was rejected".into()), false),
        );
        let editor = settings.brightness.as_ref().unwrap();
        assert!(editor.failed);
        assert_eq!(*editor.value(), 58);
        assert_eq!(settings.bottom_brightness(), Some(58));
    }

    #[test]
    fn charging_fan_requires_the_reported_capability() {
        let mut settings = SettingsUi {
            config: json!({"cpuDeviceClass": "SM8550", "chargingFanPwm": 51}),
            ..SettingsUi::default()
        };
        assert_eq!(settings.charging_fan_pwm(), None);
        settings.config["chargingFanSupported"] = json!(false);
        let _ = settings.update(Action::Set(Scalar::ChargingPwm, json!(105)));
        assert!(!settings.busy());

        settings.config["chargingFanSupported"] = json!(true);
        assert_eq!(settings.charging_fan_pwm(), Some(51));
        let _ = settings.update(Action::Set(Scalar::ChargingPwm, json!(105)));
        let _ = settings.apply_reply(settings.generation, Reply(Ok(json!(105)), false));
        assert_eq!(settings.charging_fan_pwm(), Some(105));
    }
}
