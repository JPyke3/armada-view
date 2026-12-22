//! Exhaustive check of [`reduce`].
//!
//! `spec` is the transition table. It does not call `reduce`. A change to the
//! host rules has to update this table in the same change, then `cargo xtask
//! host-check` has to pass. `bottom_lost_clears_presentation` is the property
//! that must keep failing if `BottomLost` stops clearing the link.

use armada_view_core::{
    detail, observe, reduce, visible, BottomEnv, CompositorLink, DeviceId, DeviceName,
    DeviceProfile, Host, HostEvent, Orientation, OutputPower, ParseError, PrimaryFocus,
    SecondaryPanel, SystemPower, TouchscreenName, VisiblePhase, WaylandDisplayName,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Panel {
    Thor,
    Duo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Link {
    Down,
    Up(Display),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Display {
    Secondary,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Skel {
    Unknown,
    NoSecondary,
    Secondary {
        panel: Panel,
        link: Link,
        output: OutputPower,
        system: SystemPower,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ev {
    ProfileAbsent,
    Profile(Panel),
    Bottom(Display),
    BottomLost,
    Output(OutputPower),
    System(SystemPower),
}

fn spec(state: Skel, event: Ev) -> Skel {
    match event {
        Ev::ProfileAbsent => Skel::NoSecondary,
        Ev::Profile(panel) => match state {
            Skel::Secondary {
                panel: current,
                link,
                output,
                system,
            } if current == panel => Skel::Secondary {
                panel,
                link,
                output,
                system,
            },
            _ => Skel::Secondary {
                panel,
                link: Link::Down,
                output: OutputPower::Unreported,
                system: SystemPower::Unreported,
            },
        },
        Ev::Bottom(display) => match state {
            Skel::Secondary {
                panel,
                output,
                system,
                ..
            } => Skel::Secondary {
                panel,
                link: Link::Up(display),
                output,
                system,
            },
            other => other,
        },
        Ev::BottomLost => match state {
            Skel::Secondary {
                panel,
                output,
                system,
                ..
            } => Skel::Secondary {
                panel,
                link: Link::Down,
                output,
                system,
            },
            other => other,
        },
        Ev::Output(output) => match state {
            Skel::Secondary {
                panel,
                link,
                system,
                ..
            } => Skel::Secondary {
                panel,
                link,
                output,
                system,
            },
            other => other,
        },
        Ev::System(system) => match state {
            Skel::Secondary {
                panel,
                link,
                output,
                ..
            } => Skel::Secondary {
                panel,
                link,
                output,
                system,
            },
            other => other,
        },
    }
}

#[test]
fn every_transition_matches_the_table_and_is_idempotent() {
    for state in states() {
        for event in events() {
            let once = reduce(host(state), host_event(event));
            let twice = reduce(once.clone(), host_event(event));
            assert_eq!(once, host(spec(state, event)), "{state:?} {event:?}");
            assert_eq!(twice, once, "not idempotent: {state:?} {event:?}");
            assert_presentation_matches_link(&once);
        }
    }
}

#[test]
fn bottom_lost_clears_presentation() {
    let up = presenting_host();
    assert!(up.presentation().is_some());
    let down = reduce(up, HostEvent::BottomLost);
    assert!(down.presentation().is_none());
    assert_eq!(visible(&down), VisiblePhase::Waiting);
}

#[test]
fn suspended_hides_an_up_link() {
    let host = reduce(presenting_host(), HostEvent::System(SystemPower::Suspended));
    assert_eq!(visible(&host), VisiblePhase::Suspended);
    assert!(host.presentation().is_some());
    assert_eq!(
        host.presentation().unwrap().primary_focus,
        PrimaryFocus::LeftAlone
    );
}

#[test]
fn output_off_beats_a_waiting_link_and_loses_to_suspend() {
    let waiting = reduce(Host::Unknown, HostEvent::Profile(profile(Panel::Thor)));
    let dark = reduce(waiting, HostEvent::Output(OutputPower::Off));
    assert_eq!(visible(&dark), VisiblePhase::OutputDark);
    let asleep = reduce(dark, HostEvent::System(SystemPower::Suspended));
    assert_eq!(visible(&asleep), VisiblePhase::Suspended);
}

#[test]
fn same_panel_keeps_the_link_and_a_new_device_drops_it() {
    let up = presenting_host();
    let kept = reduce(up.clone(), HostEvent::Profile(profile(Panel::Thor)));
    assert_eq!(kept, up);
    let mut renamed = profile(Panel::Thor);
    renamed.name = DeviceName::new("AYN Thor Lite").unwrap();
    let reset = reduce(up, HostEvent::Profile(renamed));
    assert!(reset.presentation().is_none());
    assert_eq!(visible(&reset), VisiblePhase::Waiting);
}

#[test]
fn bottom_env_does_not_invent_a_panel() {
    let host = observe(&device_env(None), Some(&bottom_file()), None).unwrap();
    assert_eq!(visible(&host), VisiblePhase::NoSecondary);
    assert!(host.presentation().is_none());
}

#[test]
fn observe_thor_bottom_feed_matches_the_fold() {
    let text = device_env(Some(Panel::Thor));
    let bottom = bottom_file();
    let feed = "output=off\nsystem=awake\n";
    let observed = observe(&text, Some(&bottom), Some(feed)).unwrap();
    let mut folded = reduce(Host::Unknown, HostEvent::Profile(profile(Panel::Thor)));
    folded = reduce(folded, HostEvent::BottomReady(bottom_env()));
    folded = reduce(folded, HostEvent::Output(OutputPower::Off));
    folded = reduce(folded, HostEvent::System(SystemPower::Awake));
    assert_eq!(observed, folded);
    assert_eq!(visible(&observed), VisiblePhase::OutputDark);
    assert_eq!(detail(&observed), "DSI-1 on gamescope-secondary");
}

#[test]
fn mismatched_bottom_displays_are_rejected() {
    let text = "\
WAYLAND_DISPLAY=gamescope-secondary
GAMESCOPE_WAYLAND_DISPLAY=gamescope-0
";
    let err = observe(&device_env(Some(Panel::Thor)), Some(text), None).unwrap_err();
    assert_eq!(
        err,
        armada_view_core::ObserveError::Bottom(ParseError::BottomDisplay)
    );
}

#[test]
fn unset_then_assign_keeps_the_later_display() {
    let text = "\
WAYLAND_DISPLAY=wrong
unset WAYLAND_DISPLAY
WAYLAND_DISPLAY=gamescope-secondary
GAMESCOPE_WAYLAND_DISPLAY=gamescope-secondary
";
    let host = observe(&device_env(Some(Panel::Duo)), Some(text), None).unwrap();
    assert_eq!(
        host.presentation().unwrap().display.as_str(),
        "gamescope-secondary"
    );
    match &host {
        Host::Secondary(state) => {
            assert_eq!(state.panel.orientation, Orientation::Normal);
            assert!(state.panel.force_linear);
            assert_eq!(state.panel.touchscreen.as_str(), "bottom_touchscreen");
        }
        other => panic!("expected secondary, got {other:?}"),
    }
}

#[test]
fn quoted_touchscreen_names_roundtrip_through_bash() {
    let touch = "generic ft5x06 (44)";
    let text = format!(
        "{}{}{}{}{}",
        assign("ARMADA_DEVICE_ID", "ayaneo-pocket-ds"),
        assign("ARMADA_DEVICE_NAME", "AYANEO Pocket DS"),
        assign("ARMADA_SECONDARY_CONNECTOR", "DSI-2"),
        assign("ARMADA_SECONDARY_TOUCHSCREEN", touch),
        assign("ARMADA_PANEL_ORIENTATION", "left"),
    );
    let host = observe(&text, None, None).unwrap();
    match host {
        Host::Secondary(state) => {
            assert_eq!(state.panel.touchscreen.as_str(), touch);
            assert_eq!(state.panel.orientation, Orientation::Left);
        }
        other => panic!("expected secondary, got {other:?}"),
    }
}

#[test]
fn bash_quoting_roundtrips() {
    let samples = [
        "AYN Thor",
        "generic ft5x06 (44)",
        "a'b",
        "quote\"here",
        "dollar$",
        "backslash\\",
        "unicode λ",
    ];
    for sample in samples {
        let quoted = bash_q(sample);
        let text = format!(
            "{}ARMADA_DEVICE_NAME={quoted}\n{}",
            assign("ARMADA_DEVICE_ID", "dev"),
            assign("ARMADA_SECONDARY_CONNECTOR", ""),
        );
        let armada_view_core::DeviceProfile {
            name, secondary, ..
        } = armada_view_core::parse_device_env(&text).unwrap();
        assert_eq!(name.as_str(), sample);
        assert!(secondary.is_none());
    }
}

fn assert_presentation_matches_link(host: &Host) {
    match host {
        Host::Secondary(state) => match &state.link {
            CompositorLink::Down => assert!(host.presentation().is_none()),
            CompositorLink::Up { display } => {
                let presentation = host.presentation().expect("up link presents");
                assert_eq!(&presentation.display, display);
                assert_eq!(presentation.primary_focus, PrimaryFocus::LeftAlone);
            }
        },
        _ => assert!(host.presentation().is_none()),
    }
}

fn states() -> Vec<Skel> {
    let mut states = vec![Skel::Unknown, Skel::NoSecondary];
    for panel in [Panel::Thor, Panel::Duo] {
        for link in [
            Link::Down,
            Link::Up(Display::Secondary),
            Link::Up(Display::Other),
        ] {
            for output in outputs() {
                for system in systems() {
                    states.push(Skel::Secondary {
                        panel,
                        link,
                        output,
                        system,
                    });
                }
            }
        }
    }
    states
}

fn events() -> Vec<Ev> {
    let mut events = vec![
        Ev::ProfileAbsent,
        Ev::Profile(Panel::Thor),
        Ev::Profile(Panel::Duo),
        Ev::Bottom(Display::Secondary),
        Ev::Bottom(Display::Other),
        Ev::BottomLost,
    ];
    events.extend(outputs().map(Ev::Output));
    events.extend(systems().map(Ev::System));
    events
}

fn outputs() -> [OutputPower; 3] {
    [OutputPower::Unreported, OutputPower::On, OutputPower::Off]
}

fn systems() -> [SystemPower; 3] {
    [
        SystemPower::Unreported,
        SystemPower::Awake,
        SystemPower::Suspended,
    ]
}

fn host(state: Skel) -> Host {
    match state {
        Skel::Unknown => Host::Unknown,
        Skel::NoSecondary => Host::NoSecondary {
            id: DeviceId::new("ayn-odin-2").unwrap(),
            name: DeviceName::new("AYN Odin 2").unwrap(),
        },
        Skel::Secondary {
            panel,
            link,
            output,
            system,
        } => {
            let profile = profile(panel);
            let DeviceProfile {
                id,
                name,
                secondary,
            } = profile;
            Host::Secondary(armada_view_core::SecondaryState {
                id,
                name,
                panel: secondary.unwrap(),
                link: match link {
                    Link::Down => CompositorLink::Down,
                    Link::Up(display) => CompositorLink::Up {
                        display: display_name(display),
                    },
                },
                output,
                system,
            })
        }
    }
}

fn host_event(event: Ev) -> HostEvent {
    match event {
        Ev::ProfileAbsent => HostEvent::Profile(DeviceProfile {
            id: DeviceId::new("ayn-odin-2").unwrap(),
            name: DeviceName::new("AYN Odin 2").unwrap(),
            secondary: None,
        }),
        Ev::Profile(panel) => HostEvent::Profile(profile(panel)),
        Ev::Bottom(display) => HostEvent::BottomReady(BottomEnv {
            display: display_name(display),
        }),
        Ev::BottomLost => HostEvent::BottomLost,
        Ev::Output(output) => HostEvent::Output(output),
        Ev::System(system) => HostEvent::System(system),
    }
}

fn profile(panel: Panel) -> DeviceProfile {
    let (id, name, connector, orientation, force_linear) = match panel {
        Panel::Thor => ("ayn-thor", "AYN Thor", "DSI-1", Orientation::Right, false),
        Panel::Duo => (
            "retroid-pocket-duo",
            "Retroid Pocket Duo",
            "DSI-2",
            Orientation::Normal,
            true,
        ),
    };
    DeviceProfile {
        id: DeviceId::new(id).unwrap(),
        name: DeviceName::new(name).unwrap(),
        secondary: Some(SecondaryPanel {
            connector: armada_view_core::ConnectorName::new(connector).unwrap(),
            backlight: None,
            touchscreen: TouchscreenName::new("bottom_touchscreen").unwrap(),
            orientation,
            force_linear,
        }),
    }
}

fn presenting_host() -> Host {
    let host = reduce(Host::Unknown, HostEvent::Profile(profile(Panel::Thor)));
    reduce(host, HostEvent::BottomReady(bottom_env()))
}

fn bottom_env() -> BottomEnv {
    BottomEnv {
        display: WaylandDisplayName::new("gamescope-secondary").unwrap(),
    }
}

fn display_name(display: Display) -> WaylandDisplayName {
    WaylandDisplayName::new(match display {
        Display::Secondary => "gamescope-secondary",
        Display::Other => "other-display",
    })
    .unwrap()
}

fn device_env(panel: Option<Panel>) -> String {
    match panel {
        None => format!(
            "{}{}",
            assign("ARMADA_DEVICE_ID", "ayn-odin-2"),
            assign("ARMADA_DEVICE_NAME", "AYN Odin 2"),
        ),
        Some(Panel::Thor) => format!(
            "{}{}{}{}{}",
            assign("ARMADA_DEVICE_ID", "ayn-thor"),
            assign("ARMADA_DEVICE_NAME", "AYN Thor"),
            assign("ARMADA_SECONDARY_CONNECTOR", "DSI-1"),
            assign("ARMADA_SECONDARY_TOUCHSCREEN", "bottom_touchscreen"),
            assign("ARMADA_PANEL_ORIENTATION", "right"),
        ),
        Some(Panel::Duo) => format!(
            "{}{}{}{}{}{}{}",
            assign("ARMADA_DEVICE_ID", "retroid-pocket-duo"),
            assign("ARMADA_DEVICE_NAME", "Retroid Pocket Duo"),
            assign("ARMADA_SECONDARY_CONNECTOR", "DSI-2"),
            assign("ARMADA_SECONDARY_TOUCHSCREEN", "bottom_touchscreen"),
            assign("ARMADA_PANEL_ORIENTATION", "left"),
            assign("ARMADA_SECONDARY_PANEL_ORIENTATION", "normal"),
            assign("ARMADA_SECONDARY_FORCE_LINEAR", "1"),
        ),
    }
}

fn bottom_file() -> String {
    format!(
        "{}{}",
        assign("WAYLAND_DISPLAY", "gamescope-secondary"),
        assign("GAMESCOPE_WAYLAND_DISPLAY", "gamescope-secondary"),
    )
}

fn assign(key: &str, value: &str) -> String {
    format!("{key}={}\n", bash_q(value))
}

fn bash_q(value: &str) -> String {
    let output = std::process::Command::new("bash")
        .args(["-c", "printf %q \"$1\"", "bash", value])
        .output()
        .expect("bash");
    assert!(output.status.success(), "bash printf failed");
    String::from_utf8(output.stdout).unwrap()
}
