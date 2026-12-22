//! Synchronous client for the optional Armada Control companion bridge.
//!
//! Call from a worker thread if the application has a UI event loop.

use serde::Serialize;
use serde_json::Value;
use std::fmt;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const SYSTEM_SOCKET: &str = "/run/armada/view-control.sock";

const MAX_FRAME: usize = 1024 * 1024;
const IO_TIMEOUT: Duration = Duration::from_secs(70);

/// The companion's allowlisted subset of Armada Control's Decky methods.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    GetConfig,
    SavePowerProfile,
    SetSwipeGesturesEnabled,
    SetSshEnabled,
    SetGyroEnabled,
    SetGyroOrientation,
    SetMtpEnabled,
    GetPanelCalibration,
    GetPanelRate,
    CalibratePanel,
    StepPanel,
    SetPanel,
    SavePanel,
    SetBottomScreenEnabled,
    SetBottomScreenBrightness,
    SetBottomScreenBrightnessSync,
    GetBottomScreenActive,
    SetDesktopMode,
    SetSleepMode,
    GetSleepLogsEnabled,
    SetSleepLogsEnabled,
    ReapplyPerf,
    SetControllerType,
    GetRgb,
    SetRgb,
    SetChargingFanPwm,
    GetFansState,
    SaveFanCurves,
    GetCurrentTemp,
}

#[derive(Debug)]
pub enum Error {
    Unavailable(String),
    Locked(String),
    Forbidden(String),
    Busy(String),
    InvalidRequest(String),
    Failed(String),
    Protocol(String),
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable(message)
            | Self::Locked(message)
            | Self::Forbidden(message)
            | Self::Busy(message)
            | Self::InvalidRequest(message)
            | Self::Failed(message) => f.write_str(message),
            Self::Protocol(message) => write!(f, "Invalid Armada Control response: {message}"),
            Self::Io(error) => write!(f, "Armada Control connection: {error}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[derive(Clone, Debug)]
pub struct Client {
    path: PathBuf,
}

#[derive(Serialize)]
struct Request {
    method: Method,
    args: Vec<Value>,
}

impl Client {
    /// Use the system companion socket. This never falls back to the root socket.
    pub fn system() -> Self {
        Self::at(SYSTEM_SOCKET)
    }

    /// Use an explicit companion or fixture socket.
    pub fn at(path: impl AsRef<Path>) -> Self {
        Self {
            path: path.as_ref().into(),
        }
    }

    /// Send one request and return the original Decky result, including JSON null.
    /// Requests are never retried, since a failed connection can follow a completed write.
    pub fn call(&self, method: Method, args: Vec<Value>) -> Result<Value, Error> {
        let mut request = serde_json::to_vec(&Request { method, args })
            .map_err(|error| Error::InvalidRequest(error.to_string()))?;
        request.push(b'\n');
        if request.len() > MAX_FRAME {
            return Err(Error::InvalidRequest(
                "Armada Control request is too large".into(),
            ));
        }

        let mut socket = UnixStream::connect(&self.path).map_err(|error| match error.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => {
                Error::Unavailable("Armada Control companion is not available".into())
            }
            io::ErrorKind::PermissionDenied => {
                Error::Forbidden("Access to Armada Control companion was denied".into())
            }
            _ => Error::Io(error),
        })?;
        socket.set_write_timeout(Some(IO_TIMEOUT))?;
        socket.set_read_timeout(Some(IO_TIMEOUT))?;
        socket.write_all(&request)?;

        let mut frame = Vec::new();
        BufReader::new(socket.take((MAX_FRAME + 1) as u64)).read_until(b'\n', &mut frame)?;
        if frame.len() > MAX_FRAME {
            return Err(Error::Protocol("response is too large".into()));
        }
        if frame.pop() != Some(b'\n') {
            return Err(Error::Protocol("missing response terminator".into()));
        }
        decode_response(&frame)
    }
}

fn decode_response(frame: &[u8]) -> Result<Value, Error> {
    let mut response: Value =
        serde_json::from_slice(frame).map_err(|error| Error::Protocol(error.to_string()))?;
    match response.get("ok").and_then(Value::as_bool) {
        Some(true) => response
            .get_mut("result")
            .map(Value::take)
            .ok_or_else(|| Error::Protocol("missing result".into())),
        Some(false) => {
            let message = response
                .get("error")
                .and_then(Value::as_str)
                .ok_or_else(|| Error::Protocol("missing error message".into()))?;
            let error = match response.get("code").and_then(Value::as_str) {
                Some("unavailable") => Error::Unavailable,
                Some("locked") => Error::Locked,
                Some("forbidden") => Error::Forbidden,
                Some("busy") => Error::Busy,
                Some("invalid_request") => Error::InvalidRequest,
                Some("failed") => Error::Failed,
                _ => return Err(Error::Protocol("unrecognized error code".into())),
            };
            Err(error(message.into()))
        }
        None => Err(Error::Protocol("missing response status".into())),
    }
}
