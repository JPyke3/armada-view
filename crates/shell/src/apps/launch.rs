pub(crate) mod firefox;

use super::{entries, inside_flatpak, locales, shown_in_plasma};
use armada_view_core::{parse_bottom_env, BOTTOM_ENV_FILE};
use freedesktop_desktop_entry::DesktopEntry;
use std::env;
use std::fs;
use std::io;
use std::os::fd::AsRawFd;
use std::os::raw::{c_int, c_uint, c_void};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{self, Child, Command};
use std::sync::atomic::{AtomicU32, Ordering};

const BOTTOM_ALIAS: &str = "gamescope-secondary";
const BOTTOM_SERVICE: &str = "armada-bottom-gamescope.service";
static LAUNCH_NUMBER: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BottomDisplay {
    runtime: PathBuf,
    path: PathBuf,
    socket: SocketIdentity,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SocketIdentity {
    device: u64,
    inode: u64,
    pid: c_int,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Failure {
    NoBottom,
    NoSessions,
    Entry,
    Unsupported,
    Launcher,
    NoWindow,
    Exit,
}

impl Failure {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::NoBottom => {
                "The bottom screen connection could not be verified. Nothing was opened."
            }
            Self::NoSessions => "This bottom Gamescope does not provide app sessions.",
            Self::Entry => "This entry is no longer in your Plasma menu.",
            Self::Unsupported => {
                "Only direct application launches are supported on the bottom screen."
            }
            Self::Launcher => "The bottom screen launcher could not confirm startup.",
            Self::NoWindow => "The app did not open a window on the bottom screen.",
            Self::Exit => "The application stopped with an error.",
        }
    }
}

impl BottomDisplay {
    pub(crate) fn for_shell() -> Option<Self> {
        if env::var_os("WAYLAND_SOCKET").is_some() || inside_flatpak() {
            return None;
        }
        let runtime = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?);
        if !runtime.is_absolute() {
            return None;
        }
        let runtime = runtime.canonicalize().ok()?;
        let advertised = fs::read_to_string(runtime.join(BOTTOM_ENV_FILE)).ok()?;
        if parse_bottom_env(&advertised).ok()?.display.as_str() != BOTTOM_ALIAS {
            return None;
        }
        let path = runtime.join(BOTTOM_ALIAS).canonicalize().ok()?;
        let inherited = env::var_os("WAYLAND_DISPLAY").filter(|display| !display.is_empty())?;
        if path.parent()? != runtime || runtime.join(inherited).canonicalize().ok()? != path {
            return None;
        }
        let socket = SocketIdentity::connect(&path)?;
        let cgroup = fs::read_to_string(format!("/proc/{}/cgroup", socket.pid)).ok()?;
        if !cgroup
            .lines()
            .any(|line| line.ends_with(&format!("/{BOTTOM_SERVICE}")))
        {
            return None;
        }
        Some(Self {
            runtime,
            path,
            socket,
        })
    }

    pub(crate) fn pin(&self) -> Option<LaunchSocket> {
        (Self::for_shell().as_ref() == Some(self))
            .then(|| LaunchSocket::pin(self))
            .flatten()
    }
}

pub(crate) fn app_scale(logical: iced::Size) -> f32 {
    (2.0 * crate::navigation::scale(logical)).max(1.0)
}

pub(crate) fn spawn(id: &str, wayland: &Path, session: &str, scale: f32) -> Result<Child, Failure> {
    let locales = locales();
    let entry = entries(&locales)
        .find(|entry| entry.id() == id)
        .filter(shown_in_plasma)
        .ok_or(Failure::Entry)?;
    let launch = launch_args(&entry, &locales).ok_or(Failure::Unsupported)?;
    let gtk_scale = scale.round().to_string();
    let scale = scale.to_string();
    let mut command = Command::new("/usr/bin/dbus-run-session");
    command.arg("--dbus-daemon=/usr/bin/dbus-daemon").arg("--");
    match launch {
        Launch::Direct(args) => command.args(args),
        Launch::Firefox(profile) => {
            fs::create_dir_all(&profile).map_err(|_| Failure::Launcher)?;
            firefox::configure(&mut command, wayland, &profile, &scale)
        }
    };
    command
        .env("WAYLAND_DISPLAY", wayland)
        .env("DISABLE_GAMESCOPE_WSI", "1")
        .env("ARMADA_VIEW_SESSION", session)
        .env("XDG_SESSION_TYPE", "wayland")
        .env("XDG_CURRENT_DESKTOP", "KDE")
        .env("QT_QPA_PLATFORMTHEME", "KDE")
        .env("QT_SCALE_FACTOR", &scale)
        .env("QT_WAYLAND_DISABLE_WINDOWDECORATION", "1")
        .env("GDK_SCALE", gtk_scale)
        .env("GDK_BACKEND", "wayland")
        .env("QT_QPA_PLATFORM", "wayland")
        .env("MOZ_ENABLE_WAYLAND", "1")
        .env("ELECTRON_OZONE_PLATFORM_HINT", "wayland")
        .env("SDL_VIDEODRIVER", "wayland")
        .env("SDL_VIDEO_DRIVER", "wayland");
    for inherited in [
        "QT_SCREEN_SCALE_FACTORS",
        "QT_FONT_DPI",
        "GDK_DPI_SCALE",
        "DISPLAY",
        "XAUTHORITY",
        "WAYLAND_SOCKET",
        "GAMESCOPE_WAYLAND_DISPLAY",
        "GAMESCOPE_XWAYLAND_DISPLAY",
        "DBUS_SESSION_BUS_ADDRESS",
        "DBUS_STARTER_ADDRESS",
        "DBUS_STARTER_BUS_TYPE",
        "DESKTOP_STARTUP_ID",
        "XDG_ACTIVATION_TOKEN",
    ] {
        command.env_remove(inherited);
    }
    if let Some(dir) = entry.path().filter(|path| !path.is_empty()) {
        command.current_dir(dir);
    }
    command.spawn().map_err(|err| {
        eprintln!("armada-view: launching {id}: {err}");
        Failure::Launcher
    })
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Launch {
    Direct(Vec<String>),
    Firefox(PathBuf),
}

pub(super) fn launch_args(entry: &DesktopEntry, locales: &[String]) -> Option<Launch> {
    let command = entry.parse_exec_with_uris(&[], locales).ok()?;
    let (program, args) = command.split_first()?;
    if entry.id() == "org.mozilla.firefox"
        && matches!(program.as_str(), "firefox" | "/usr/bin/firefox")
        && args.is_empty()
        && !entry.terminal()
        && entry.path().is_none_or(str::is_empty)
    {
        let data = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
            .filter(|path| path.is_absolute())?;
        return Some(Launch::Firefox(data.join("armada-view/firefox")));
    }
    direct_launch(entry, program, args).then_some(Launch::Direct(command))
}

fn direct_launch(entry: &DesktopEntry, executable: &str, args: &[String]) -> bool {
    let Some(program) = Path::new(executable)
        .file_name()
        .and_then(|name| name.to_str())
    else {
        return false;
    };
    !entry.terminal()
        && entry
            .path()
            .is_none_or(|dir| dir.is_empty() || Path::new(dir).is_absolute())
        && !explicit_uri(executable)
        && !known_handoff(entry.id())
        && !known_handoff(program)
        && !entry
            .categories()
            .is_some_and(|categories| categories.contains(&"WebBrowser"))
        && !entry.mime_type().is_some_and(|types| {
            types
                .iter()
                .any(|mime| mime.starts_with("x-scheme-handler/"))
        })
        && !args.iter().any(|arg| {
            let (key, value) = arg.split_once('=').unwrap_or((arg, arg));
            explicit_uri(arg)
                || explicit_uri(value)
                || matches!(
                    key,
                    "--display"
                        | "-display"
                        | "--wayland-display"
                        | "--remote"
                        | "-remote"
                        | "--open-url"
                        | "--new-tab"
                        | "--reuse-window"
                        | "--gapplication-service"
                )
        })
        && (program != "flatpak" || flatpak_export(entry, args))
}

fn explicit_uri(arg: &str) -> bool {
    arg.trim_start().split_once(':').is_some_and(|(scheme, _)| {
        let mut bytes = scheme.bytes();
        bytes
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic())
            && bytes.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'))
    })
}

fn known_handoff(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    matches!(
        name.as_str(),
        "xdg-open"
            | "steamos-session-select"
            | "armada-view"
            | "waydroid"
            | "wheekboard"
            | "xdg-email"
            | "gio"
            | "kioclient"
            | "kioclient5"
            | "kioclient6"
            | "kde-open"
            | "kde-open5"
            | "kde-open6"
            | "kstart"
            | "kstart5"
            | "kstart6"
            | "plasma-open-settings"
            | "gtk-launch"
            | "dex"
            | "exo-open"
            | "xdg-launch"
            | "sensible-browser"
            | "x-www-browser"
            | "www-browser"
            | "open"
            | "gnome-open"
            | "flatpak-spawn"
            | "snap"
            | "systemd-run"
            | "systemctl"
            | "busctl"
            | "dbus-send"
            | "gdbus"
            | "qdbus"
            | "qdbus6"
            | "qdbus-qt6"
            | "env"
            | "sh"
            | "bash"
            | "dash"
            | "zsh"
            | "fish"
            | "busybox"
            | "nohup"
            | "setsid"
            | "sudo"
            | "pkexec"
    ) || ["google-chrome", "microsoft-edge", "tor-browser"]
        .into_iter()
        .any(|browser| {
            name == browser
                || name
                    .strip_prefix(browser)
                    .is_some_and(|rest| rest.starts_with('-'))
        })
        || name.split('.').any(|part| {
            let family = part.split(['-', '_']).next().unwrap_or(part);
            matches!(
                family,
                "steam"
                    | "steamwebhelper"
                    | "firefox"
                    | "waterfox"
                    | "librewolf"
                    | "chromium"
                    | "chrome"
                    | "brave"
                    | "vivaldi"
                    | "opera"
                    | "zen"
                    | "msedge"
                    | "epiphany"
                    | "electron"
                    | "cursor"
                    | "code"
                    | "codium"
                    | "discord"
                    | "slack"
                    | "spotify"
                    | "thunderbird"
                    | "libreoffice"
                    | "soffice"
            )
        })
}

fn flatpak_export(entry: &DesktopEntry, args: &[String]) -> bool {
    let Some((subcommand, args)) = args.split_first() else {
        return false;
    };
    if subcommand != "run" {
        return false;
    }
    for arg in args {
        match arg.split_once('=') {
            Some(("--arch" | "--branch", value)) if !value.is_empty() => {}
            Some(("--command", value)) => {
                let Some(command) = Path::new(value).file_name().and_then(|name| name.to_str())
                else {
                    return false;
                };
                if command == "flatpak" || known_handoff(command) {
                    return false;
                }
            }
            _ if arg == "--file-forwarding" => {}
            _ => {
                return arg == entry.id() && entry.desktop_entry("X-Flatpak") == Some(arg.as_str())
            }
        }
    }
    false
}

pub(crate) struct LaunchSocket(PathBuf);

impl LaunchSocket {
    fn pin(target: &BottomDisplay) -> Option<Self> {
        let number = LAUNCH_NUMBER.fetch_add(1, Ordering::Relaxed);
        let dir = target.runtime.join("armada-view-sockets");
        fs::create_dir_all(&dir).ok()?;
        if !dir.symlink_metadata().ok()?.is_dir() {
            return None;
        }
        let path = dir.join(format!("{}-{number}", process::id()));
        // Linux resolves filesystem Unix sockets by inode, so a new listener at the old path cannot inherit this name.
        fs::hard_link(&target.path, &path).ok()?;
        let socket = Self(path);
        (SocketIdentity::connect(&socket.0)? == target.socket).then_some(socket)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for LaunchSocket {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.with_extension("firefox"));
        let _ = fs::remove_file(&self.0);
    }
}

impl SocketIdentity {
    fn connect(path: &Path) -> Option<Self> {
        let metadata = fs::symlink_metadata(path).ok()?;
        if !metadata.file_type().is_socket() {
            return None;
        }
        let stream = UnixStream::connect(path).ok()?;
        Some(Self {
            device: metadata.dev(),
            inode: metadata.ino(),
            pid: peer_pid(&stream).ok()?,
        })
    }
}

#[repr(C)]
#[derive(Default)]
struct PeerCredentials {
    pid: c_int,
    uid: c_uint,
    gid: c_uint,
}

unsafe extern "C" {
    fn getsockopt(
        fd: c_int,
        level: c_int,
        name: c_int,
        value: *mut c_void,
        len: *mut c_uint,
    ) -> c_int;
}

fn peer_pid(stream: &UnixStream) -> io::Result<c_int> {
    const SOL_SOCKET: c_int = 1;
    const SO_PEERCRED: c_int = 17;
    let mut credentials = PeerCredentials::default();
    let mut len = size_of::<PeerCredentials>() as c_uint;
    // SO_PEERCRED writes one Linux ucred to the buffer of the supplied length.
    let result = unsafe {
        getsockopt(
            stream.as_raw_fd(),
            SOL_SOCKET,
            SO_PEERCRED,
            (&mut credentials as *mut PeerCredentials).cast(),
            &mut len,
        )
    };
    if result == -1 {
        return Err(io::Error::last_os_error());
    }
    if len != size_of::<PeerCredentials>() as c_uint || credentials.pid <= 0 {
        return Err(io::Error::other("missing Wayland peer credentials"));
    }
    Ok(credentials.pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_scale_uses_the_logical_panel_once() {
        for (width, height) in [
            (1240, 1080),
            (1280, 960),
            (1024, 768),
            (960, 720),
            (620, 540),
        ] {
            let panel = iced::Size::new(width as f32, height as f32);
            assert!((panel.height / app_scale(panel) - 540.0).abs() < 0.01);
        }
    }

    #[test]
    fn companion_firefox_uses_a_separate_profile() {
        let entry = |exec: &str| {
            DesktopEntry::from_str::<&str>(
                "org.mozilla.firefox.desktop",
                &format!("[Desktop Entry]\nType=Application\nName=Firefox\nCategories=Network;WebBrowser;\nExec={exec}\n"),
                None,
            )
            .unwrap()
        };
        let launch = launch_args(&entry("firefox %u"), &[]).expect("native Firefox");
        assert!(matches!(launch, Launch::Firefox(path) if path.ends_with("armada-view/firefox")));
        for exec in [
            "firefox --new-tab %u",
            "firefox --profile /tmp/other",
            "other",
        ] {
            assert!(launch_args(&entry(exec), &[]).is_none());
        }
    }

    #[test]
    fn app_picker_only_offers_direct_window_launches() {
        let args = |fields: &str| {
            let entry = DesktopEntry::from_str::<&str>(
                "test.desktop",
                &format!("[Desktop Entry]\nType=Application\nName=Test\n{fields}\n"),
                None,
            )
            .unwrap();
            launch_args(&entry, &[])
        };
        assert_eq!(
            args("Exec=dolphin %U").unwrap(),
            Launch::Direct(vec!["dolphin".into()])
        );
        for fields in [
            "Exec=steamos-session-select gamescope",
            "Exec=/usr/bin/wheekboard --backend uinput",
            "Exec=waydroid",
            "Exec=armada-view",
            "Exec=htop\nTerminal=true",
            "Exec=browser\nCategories=Network;WebBrowser;",
            "Exec=dolphin --display=:0",
            "Exec=dolphin\nPath=relative",
            "DBusActivatable=true",
        ] {
            assert!(args(fields).is_none(), "{fields}");
        }
    }
}
