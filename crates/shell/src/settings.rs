use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::io;
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::time::Duration;

const DEFAULT_AMBIENT_SECONDS: NonZeroU64 = NonZeroU64::new(60).unwrap();

#[derive(Clone, Copy, Deserialize, Serialize)]
pub struct Settings {
    pub ambient_seconds: NonZeroU64,
}

impl Settings {
    pub fn path() -> Option<PathBuf> {
        let config = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
        Some(config.join("armada-view/settings.json"))
    }

    pub fn from_env() -> Self {
        Self::fallback(env::var("ARMADA_VIEW_AMBIENT_SECONDS").ok().as_deref())
    }

    fn fallback(seconds: Option<&str>) -> Self {
        Self {
            ambient_seconds: seconds
                .and_then(|value| value.parse().ok())
                .unwrap_or(DEFAULT_AMBIENT_SECONDS),
        }
    }

    pub fn ambient_timeout(self) -> Duration {
        Duration::from_secs(self.ambient_seconds.get())
    }

    pub fn load(path: &Path) -> io::Result<Option<Self>> {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(io::Error::other),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(err) => Err(err),
        }
    }

    pub fn save(self, path: &Path) -> io::Result<()> {
        let bytes = serde_json::to_vec_pretty(&self).map_err(io::Error::other)?;
        fs::create_dir_all(path.parent().expect("settings file has a parent directory"))?;
        let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
        let result = fs::write(&temporary, bytes).and_then(|()| fs::rename(&temporary, path));
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_override_requires_positive_whole_seconds() {
        for value in [
            None,
            Some(""),
            Some("0"),
            Some("-3"),
            Some("1.5"),
            Some("abc"),
        ] {
            assert_eq!(
                Settings::fallback(value).ambient_timeout(),
                Duration::from_secs(60)
            );
        }
        assert_eq!(
            Settings::fallback(Some("3")).ambient_timeout(),
            Duration::from_secs(3)
        );
    }

    #[test]
    fn saved_timeout_can_be_loaded_again() {
        let dir = env::temp_dir().join(format!("armada-view-settings-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("armada-view/settings.json");
        assert!(Settings::load(&path).unwrap().is_none());
        Settings::fallback(Some("120")).save(&path).unwrap();
        Settings::fallback(Some("300")).save(&path).unwrap();
        assert_eq!(
            Settings::load(&path).unwrap().unwrap().ambient_timeout(),
            Duration::from_secs(300),
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
