//! Host model for the second screen.
//!
//! Armada publishes a device profile and a bottom-compositor environment as
//! shell assignments. This crate parses those bytes once and folds them into
//! [`Host`]. The iced shell renders [`visible`] and does not own the rules.

mod host;
pub mod library;
mod name;
mod parse;

pub use host::{
    detail, observe, reduce, visible, BottomEnv, CompositorLink, DeviceProfile, Host, HostEvent,
    ObserveError, Orientation, OutputPower, Presentation, PrimaryFocus, SecondaryPanel,
    SecondaryState, SystemPower, VisiblePhase,
};
pub use library::{
    artwork_screen, parse_library_paths, parse_manifest_name, parse_running_app, parse_selection,
    AppId, ArtPresence, ArtworkScreen, GameName, LibraryError, Selection,
};
pub use name::{
    ConnectorName, DeviceId, DeviceName, NameError, TouchscreenName, WaylandDisplayName,
};
pub use parse::{parse_bottom_env, parse_device_env, parse_feed, FeedSnapshot, ParseError};

/// File name `bottom-gamescope-ready` writes under `$XDG_RUNTIME_DIR`.
pub const BOTTOM_ENV_FILE: &str = "armada-bottom-env";

/// Proposed snapshot Armada does not write yet. Absent means power is unreported.
pub const FEED_FILE: &str = "armada-view-feed";

/// Oriented Thor bottom screen.
///
/// `ch13726a,thor` scans 1080×1240. The device tree rotates that panel 90°
/// and the bottom touchscreen swaps its 1080×1240 axes, so the surface the
/// client fills is 1240×1080.
pub const THOR_BOTTOM_WIDTH: f32 = 1240.0;
pub const THOR_BOTTOM_HEIGHT: f32 = 1080.0;
