//! What the second screen is doing.
//!
//! The shell rebuilds this from files on every poll, starting at [`Host::Unknown`].
//! A repeated event is a no-op once the matching fact is already stored, so a
//! poll that rereads the same files does not flap the window.

use crate::name::{ConnectorName, DeviceId, DeviceName, TouchscreenName, WaylandDisplayName};
use crate::parse::{parse_bottom_env, parse_device_env, parse_feed, ParseError};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceProfile {
    pub id: DeviceId,
    pub name: DeviceName,
    pub secondary: Option<SecondaryPanel>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecondaryPanel {
    pub connector: ConnectorName,
    pub backlight: Option<String>,
    pub touchscreen: TouchscreenName,
    pub orientation: Orientation,
    pub force_linear: bool,
}

/// Recorded from device-env. The bottom gamescope already applies it with
/// `--force-orientation`, so the shell does not rotate again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    Normal,
    Left,
    Right,
    Inverted,
}

impl Orientation {
    pub fn parse(raw: &str) -> Option<Self> {
        Some(match raw {
            "normal" => Self::Normal,
            "left" => Self::Left,
            "right" => Self::Right,
            "inverted" => Self::Inverted,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BottomEnv {
    pub display: WaylandDisplayName,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputPower {
    Unreported,
    On,
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemPower {
    Unreported,
    Awake,
    Suspended,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompositorLink {
    Down,
    Up { display: WaylandDisplayName },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecondaryState {
    pub id: DeviceId,
    pub name: DeviceName,
    pub panel: SecondaryPanel,
    pub link: CompositorLink,
    pub output: OutputPower,
    pub system: SystemPower,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Host {
    Unknown,
    NoSecondary { id: DeviceId, name: DeviceName },
    Secondary(SecondaryState),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostEvent {
    Profile(DeviceProfile),
    BottomReady(BottomEnv),
    BottomLost,
    Output(OutputPower),
    System(SystemPower),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisiblePhase {
    Starting,
    NoSecondary,
    Waiting,
    Presenting,
    OutputDark,
    Suspended,
}

impl VisiblePhase {
    pub fn label(self) -> &'static str {
        match self {
            Self::Starting => "Starting",
            Self::NoSecondary => "No second screen",
            Self::Waiting => "Waiting for bottom screen",
            Self::Presenting => "On bottom screen",
            Self::OutputDark => "Bottom screen off",
            Self::Suspended => "Suspended",
        }
    }
}

/// The only focus policy the shell can ask for. There is no variant that
/// activates the game-mode display.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimaryFocus {
    LeftAlone,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Presentation {
    pub display: WaylandDisplayName,
    pub primary_focus: PrimaryFocus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObserveError {
    Device(ParseError),
    Bottom(ParseError),
    Feed(ParseError),
}

pub fn reduce(host: Host, event: HostEvent) -> Host {
    match event {
        HostEvent::Profile(profile) => apply_profile(host, profile),
        HostEvent::BottomReady(env) => map_secondary(host, |state| SecondaryState {
            link: CompositorLink::Up {
                display: env.display,
            },
            ..state
        }),
        HostEvent::BottomLost => map_secondary(host, |state| SecondaryState {
            link: CompositorLink::Down,
            ..state
        }),
        HostEvent::Output(output) => {
            map_secondary(host, |state| SecondaryState { output, ..state })
        }
        HostEvent::System(system) => {
            map_secondary(host, |state| SecondaryState { system, ..state })
        }
    }
}

pub fn observe(
    device_env: &str,
    bottom_env: Option<&str>,
    feed: Option<&str>,
) -> Result<Host, ObserveError> {
    let profile = parse_device_env(device_env).map_err(ObserveError::Device)?;
    let mut host = reduce(Host::Unknown, HostEvent::Profile(profile));
    host = match bottom_env {
        Some(text) => {
            let env = parse_bottom_env(text).map_err(ObserveError::Bottom)?;
            reduce(host, HostEvent::BottomReady(env))
        }
        None => reduce(host, HostEvent::BottomLost),
    };
    if let Some(text) = feed {
        let snapshot = parse_feed(text).map_err(ObserveError::Feed)?;
        if let Some(output) = snapshot.output {
            host = reduce(host, HostEvent::Output(output));
        }
        if let Some(system) = snapshot.system {
            host = reduce(host, HostEvent::System(system));
        }
    }
    Ok(host)
}

pub fn visible(host: &Host) -> VisiblePhase {
    match host {
        Host::Unknown => VisiblePhase::Starting,
        Host::NoSecondary { .. } => VisiblePhase::NoSecondary,
        Host::Secondary(state) => {
            if state.system == SystemPower::Suspended {
                return VisiblePhase::Suspended;
            }
            if state.output == OutputPower::Off {
                return VisiblePhase::OutputDark;
            }
            match state.link {
                CompositorLink::Down => VisiblePhase::Waiting,
                CompositorLink::Up { .. } => VisiblePhase::Presenting,
            }
        }
    }
}

pub fn detail(host: &Host) -> String {
    match host {
        Host::Unknown => "Device profile has not been read.".to_string(),
        Host::NoSecondary { name, .. } => name.as_str().to_string(),
        Host::Secondary(state) => match &state.link {
            CompositorLink::Up { display } => {
                format!("{} on {}", state.panel.connector.as_str(), display.as_str())
            }
            CompositorLink::Down => state.panel.connector.as_str().to_string(),
        },
    }
}

impl Host {
    pub fn presentation(&self) -> Option<Presentation> {
        match self {
            Self::Secondary(state) => match &state.link {
                CompositorLink::Up { display } => Some(Presentation {
                    display: display.clone(),
                    primary_focus: PrimaryFocus::LeftAlone,
                }),
                CompositorLink::Down => None,
            },
            _ => None,
        }
    }
}

fn apply_profile(host: Host, profile: DeviceProfile) -> Host {
    match profile.secondary {
        None => Host::NoSecondary {
            id: profile.id,
            name: profile.name,
        },
        Some(panel) => {
            if let Host::Secondary(state) = &host {
                if state.id == profile.id && state.name == profile.name && state.panel == panel {
                    return host;
                }
            }
            Host::Secondary(SecondaryState {
                id: profile.id,
                name: profile.name,
                panel,
                link: CompositorLink::Down,
                output: OutputPower::Unreported,
                system: SystemPower::Unreported,
            })
        }
    }
}

fn map_secondary(host: Host, change: impl FnOnce(SecondaryState) -> SecondaryState) -> Host {
    match host {
        Host::Secondary(state) => Host::Secondary(change(state)),
        other => other,
    }
}
