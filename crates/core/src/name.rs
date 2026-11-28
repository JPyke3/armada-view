//! Names that must not be mixed up: a connector is not a touchscreen, and a
//! Wayland display name is not a device id.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceId(String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceName(String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectorName(String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TouchscreenName(String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaylandDisplayName(String);

impl DeviceId {
    pub fn new(raw: &str) -> Result<Self, NameError> {
        if is_token(raw) {
            Ok(Self(raw.to_string()))
        } else {
            Err(NameError)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl DeviceName {
    pub fn new(raw: &str) -> Result<Self, NameError> {
        if is_line(raw) {
            Ok(Self(raw.to_string()))
        } else {
            Err(NameError)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl ConnectorName {
    pub fn new(raw: &str) -> Result<Self, NameError> {
        if is_token(raw) {
            Ok(Self(raw.to_string()))
        } else {
            Err(NameError)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TouchscreenName {
    pub fn new(raw: &str) -> Result<Self, NameError> {
        if is_line(raw) {
            Ok(Self(raw.to_string()))
        } else {
            Err(NameError)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl WaylandDisplayName {
    pub fn new(raw: &str) -> Result<Self, NameError> {
        if is_token(raw) && !raw.contains('/') {
            Ok(Self(raw.to_string()))
        } else {
            Err(NameError)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn is_token(raw: &str) -> bool {
    !raw.is_empty()
        && !raw
            .chars()
            .any(|c| c.is_whitespace() || c == '\0' || c == '=')
}

fn is_line(raw: &str) -> bool {
    !raw.is_empty()
        && !raw
            .chars()
            .any(|c| c == '\n' || c == '\r' || c == '\0' || c == '=')
}
