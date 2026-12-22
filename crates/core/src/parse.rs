//! Parsers for the shell-assignment files Armada already writes.
//!
//! `device-env` prints `printf %q` assignments. `bottom-gamescope-ready` writes
//! the same style, including `unset` lines, then forces `WAYLAND_DISPLAY`.

use crate::name::{
    ConnectorName, DeviceId, DeviceName, NameError, TouchscreenName, WaylandDisplayName,
};
use crate::{BottomEnv, DeviceProfile, Orientation, OutputPower, SecondaryPanel, SystemPower};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    BadLine,
    BadEscape,
    BadName,
    MissingDeviceId,
    MissingDeviceName,
    HalfSecondary,
    BadOrientation,
    BadForceLinear,
    BottomDisplay,
    BadFeed,
}

impl From<NameError> for ParseError {
    fn from(_: NameError) -> Self {
        Self::BadName
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedSnapshot {
    pub output: Option<OutputPower>,
    pub system: Option<SystemPower>,
}

pub fn parse_device_env(text: &str) -> Result<DeviceProfile, ParseError> {
    let map = parse_assignments(text)?;
    let id = DeviceId::new(required(
        &map,
        "ARMADA_DEVICE_ID",
        ParseError::MissingDeviceId,
    )?)?;
    let name = DeviceName::new(required(
        &map,
        "ARMADA_DEVICE_NAME",
        ParseError::MissingDeviceName,
    )?)?;
    let orientation = orientation_of(&map)?;
    let force_linear = force_linear_of(&map)?;
    let connector = blank_as_none(map.get("ARMADA_SECONDARY_CONNECTOR")).map(str::to_string);
    let touchscreen = blank_as_none(map.get("ARMADA_SECONDARY_TOUCHSCREEN")).map(str::to_string);
    let secondary = match (connector, touchscreen) {
        (None, None) => None,
        (Some(connector), Some(touchscreen)) => Some(SecondaryPanel {
            connector: ConnectorName::new(&connector)?,
            backlight: blank_as_none(map.get("ARMADA_SECONDARY_BACKLIGHT"))
                .filter(|name| !name.contains('/') && !matches!(*name, "." | ".."))
                .map(str::to_owned),
            touchscreen: TouchscreenName::new(&touchscreen)?,
            orientation,
            force_linear,
        }),
        _ => return Err(ParseError::HalfSecondary),
    };
    Ok(DeviceProfile {
        id,
        name,
        secondary,
    })
}

pub fn parse_bottom_env(text: &str) -> Result<BottomEnv, ParseError> {
    let map = parse_assignments(text)?;
    let wayland = map.get("WAYLAND_DISPLAY").map(String::as_str).unwrap_or("");
    let gamescope = map
        .get("GAMESCOPE_WAYLAND_DISPLAY")
        .map(String::as_str)
        .unwrap_or("");
    if wayland.is_empty() || wayland != gamescope {
        return Err(ParseError::BottomDisplay);
    }
    Ok(BottomEnv {
        display: WaylandDisplayName::new(wayland)?,
    })
}

pub fn parse_feed(text: &str) -> Result<FeedSnapshot, ParseError> {
    let map = parse_assignments(text)?;
    Ok(FeedSnapshot {
        output: match map.get("output").map(String::as_str) {
            None => None,
            Some("on") => Some(OutputPower::On),
            Some("off") => Some(OutputPower::Off),
            Some(_) => return Err(ParseError::BadFeed),
        },
        system: match map.get("system").map(String::as_str) {
            None => None,
            Some("awake") => Some(SystemPower::Awake),
            Some("suspended") => Some(SystemPower::Suspended),
            Some(_) => return Err(ParseError::BadFeed),
        },
    })
}

fn orientation_of(map: &HashMap<String, String>) -> Result<Orientation, ParseError> {
    let primary = map
        .get("ARMADA_PANEL_ORIENTATION")
        .map(String::as_str)
        .unwrap_or("");
    let secondary = map
        .get("ARMADA_SECONDARY_PANEL_ORIENTATION")
        .map(String::as_str)
        .unwrap_or("");
    let chosen = if secondary.is_empty() {
        primary
    } else {
        secondary
    };
    if chosen.is_empty() {
        return Ok(Orientation::Normal);
    }
    Orientation::parse(chosen).ok_or(ParseError::BadOrientation)
}

fn force_linear_of(map: &HashMap<String, String>) -> Result<bool, ParseError> {
    match map
        .get("ARMADA_SECONDARY_FORCE_LINEAR")
        .map(String::as_str)
        .unwrap_or("")
    {
        "" | "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(ParseError::BadForceLinear),
    }
}

fn required<'a>(
    map: &'a HashMap<String, String>,
    key: &str,
    missing: ParseError,
) -> Result<&'a str, ParseError> {
    match map.get(key).map(String::as_str) {
        Some(value) if !value.is_empty() => Ok(value),
        _ => Err(missing),
    }
}

fn blank_as_none(value: Option<&String>) -> Option<&str> {
    match value.map(String::as_str) {
        Some(value) if !value.is_empty() => Some(value),
        _ => None,
    }
}

fn parse_assignments(text: &str) -> Result<HashMap<String, String>, ParseError> {
    let mut map = HashMap::new();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix("unset ") {
            let name = name.trim();
            if !is_key(name) {
                return Err(ParseError::BadLine);
            }
            map.remove(name);
            continue;
        }
        let (key, value) = line.split_once('=').ok_or(ParseError::BadLine)?;
        if !is_key(key) {
            return Err(ParseError::BadLine);
        }
        map.insert(key.to_string(), unescape_word(value)?);
    }
    Ok(map)
}

fn is_key(key: &str) -> bool {
    let mut chars = key.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn unescape_word(input: &str) -> Result<String, ParseError> {
    let mut out = Vec::with_capacity(input.len());
    let mut bytes = input.bytes().peekable();
    while let Some(byte) = bytes.next() {
        match byte {
            b'\'' => loop {
                match bytes.next() {
                    Some(b'\'') => break,
                    Some(inner) => out.push(inner),
                    None => return Err(ParseError::BadEscape),
                }
            },
            b'$' if bytes.peek() == Some(&b'\'') => {
                bytes.next();
                loop {
                    match bytes.next() {
                        Some(b'\'') => break,
                        Some(b'\\') => out.push(unescape_ansi(&mut bytes)?),
                        Some(inner) => out.push(inner),
                        None => return Err(ParseError::BadEscape),
                    }
                }
            }
            b'\\' => out.push(bytes.next().ok_or(ParseError::BadEscape)?),
            _ => out.push(byte),
        }
    }
    String::from_utf8(out).map_err(|_| ParseError::BadEscape)
}

fn unescape_ansi(bytes: &mut std::iter::Peekable<std::str::Bytes<'_>>) -> Result<u8, ParseError> {
    Ok(match bytes.next().ok_or(ParseError::BadEscape)? {
        b'n' => b'\n',
        b't' => b'\t',
        b'r' => b'\r',
        digit @ b'0'..=b'7' => {
            let mut value = u16::from(digit - b'0');
            for _ in 0..2 {
                let Some(next) = bytes.next_if(|byte| matches!(byte, b'0'..=b'7')) else {
                    break;
                };
                value = value * 8 + u16::from(next - b'0');
            }
            u8::try_from(value).map_err(|_| ParseError::BadEscape)?
        }
        other => other,
    })
}

#[test]
fn posix_printf_quotes_utf8_as_octal_bytes() {
    assert_eq!(unescape_word(r"$'Deck \316\273'").unwrap(), "Deck λ");
    for invalid in [r"$'\316'", r"$'\400'"] {
        assert_eq!(unescape_word(invalid), Err(ParseError::BadEscape));
    }
}
