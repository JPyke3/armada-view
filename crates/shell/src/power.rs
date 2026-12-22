use armada_view_core::{Host, OutputPower, SecondaryPanel, SystemPower};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub struct Monitor {
    runtime: PathBuf,
    connector: Option<PathBuf>,
    backlight: Option<PathBuf>,
    last_suspend: Option<SystemTime>,
}

impl Monitor {
    pub fn from_env(host: &Host) -> Option<Self> {
        let Host::Secondary(state) = host else {
            return None;
        };
        let runtime = std::env::var_os("ARMADA_VIEW_POWER_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/run/armada/view"));
        runtime
            .is_dir()
            .then(|| Self::new(runtime, Path::new("/sys/class"), &state.panel))
    }

    fn new(runtime: PathBuf, sys: &Path, panel: &SecondaryPanel) -> Self {
        let connector = fs::read_dir(sys.join("drm")).ok().and_then(|entries| {
            entries.flatten().find_map(|entry| {
                let name = entry.file_name();
                let (card, output) = name.to_str()?.strip_prefix("card")?.split_once('-')?;
                card.parse::<u32>().ok()?;
                (output == panel.connector.as_str()).then(|| entry.path())
            })
        });
        let backlight = panel
            .backlight
            .as_ref()
            .map(|name| sys.join("backlight").join(name).join("bl_power"));
        let last_suspend = suspend_stamp(&runtime);
        Self {
            runtime,
            connector,
            backlight,
            last_suspend,
        }
    }

    pub fn poll(&mut self, host: &mut Host) -> bool {
        let Host::Secondary(state) = host else {
            return false;
        };
        let sleeping = self.runtime.join("suspend.active").exists();
        state.system = if sleeping {
            SystemPower::Suspended
        } else {
            SystemPower::Awake
        };
        state.output = self.output();
        let stamp = suspend_stamp(&self.runtime);
        let resumed = stamp.is_some() && stamp != self.last_suspend;
        self.last_suspend = stamp;
        resumed
    }

    fn output(&self) -> OutputPower {
        let read = |path: &Path| fs::read_to_string(path).ok();
        if self
            .backlight
            .as_deref()
            .and_then(read)
            .is_some_and(|v| matches!(v.trim(), "1" | "2" | "3" | "4"))
        {
            return OutputPower::Off;
        }
        let Some(connector) = &self.connector else {
            return OutputPower::Unreported;
        };
        match (
            read(&connector.join("enabled")).as_deref().map(str::trim),
            read(&connector.join("dpms")).as_deref().map(str::trim),
        ) {
            (Some("disabled"), _) | (_, Some("Off" | "Suspend" | "Standby")) => OutputPower::Off,
            (Some("enabled"), _) | (_, Some("On")) => OutputPower::On,
            _ => OutputPower::Unreported,
        }
    }
}

fn suspend_stamp(runtime: &Path) -> Option<SystemTime> {
    runtime
        .join("last-suspend")
        .metadata()
        .ok()?
        .modified()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use armada_view_core::{observe, visible, VisiblePhase};

    #[test]
    fn wakes_after_a_frozen_user_session_and_tracks_only_the_lower_panel() {
        let root = std::env::temp_dir().join(format!("view-power-{}", std::process::id()));
        let panel = root.join("drm/card1-DSI-1");
        let backlight = root.join("backlight/ae94000.dsi.0");
        for path in [&panel, &root.join("drm/card1-DSI-2"), &backlight] {
            fs::create_dir_all(path).unwrap();
        }
        fs::write(root.join("drm/card1-DSI-2/enabled"), "disabled\n").unwrap();
        fs::write(panel.join("enabled"), "enabled\n").unwrap();
        fs::write(backlight.join("bl_power"), "0\n").unwrap();
        let device = "ARMADA_DEVICE_ID=ayn-thor\nARMADA_DEVICE_NAME=Thor\nARMADA_SECONDARY_CONNECTOR=DSI-1\nARMADA_SECONDARY_TOUCHSCREEN=touch\nARMADA_SECONDARY_BACKLIGHT=ae94000.dsi.0\n";
        let bottom =
            "WAYLAND_DISPLAY=gamescope-secondary\nGAMESCOPE_WAYLAND_DISPLAY=gamescope-secondary";
        let mut host = observe(device, Some(bottom), None).unwrap();
        let Host::Secondary(state) = &host else {
            panic!()
        };
        let mut monitor = Monitor::new(root.clone(), &root, &state.panel);
        assert!(!monitor.poll(&mut host));
        assert_eq!(visible(&host), VisiblePhase::Presenting);
        fs::write(backlight.join("bl_power"), "4\n").unwrap();
        monitor.poll(&mut host);
        assert_eq!(visible(&host), VisiblePhase::OutputDark);
        fs::write(root.join("suspend.active"), "").unwrap();
        monitor.poll(&mut host);
        assert_eq!(visible(&host), VisiblePhase::Suspended);
        fs::remove_file(root.join("suspend.active")).unwrap();
        fs::write(backlight.join("bl_power"), "0\n").unwrap();
        fs::write(panel.join("dpms"), "Off\n").unwrap();
        monitor.poll(&mut host);
        assert_eq!(visible(&host), VisiblePhase::OutputDark);
        fs::write(panel.join("dpms"), "On\n").unwrap();
        fs::write(root.join("last-suspend"), "").unwrap();
        assert!(monitor.poll(&mut host));
        assert!(!monitor.poll(&mut host));
        assert_eq!(visible(&host), VisiblePhase::Presenting);
        fs::remove_dir_all(root).unwrap();
    }
}
