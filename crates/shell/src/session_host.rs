use serde::{de::DeserializeOwned, Deserialize};
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::raw::{c_int, c_uint, c_ushort};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, OpenOptionsExt};
use std::os::unix::net::{SocketAddr, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{self, Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

const STARTUP_TIMEOUT: Duration = Duration::from_secs(3);
const IPC_TIMEOUT: Duration = Duration::from_millis(500);
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(1);
const RETRY_INTERVAL: Duration = Duration::from_millis(20);
const MAX_REPLY: usize = 4 * 1024 * 1024;
const MAX_CAPTURE: u64 = 32 * 1024 * 1024;
const MAGIC: &[u8; 6] = b"i3-ipc";
const RUN_COMMAND: u32 = 0;
const GET_OUTPUTS: u32 = 3;
const GET_TREE: u32 = 4;
static NEXT_NAME: AtomicU64 = AtomicU64::new(0);

pub(crate) struct Host {
    _sway: RunningChild,
    _runtime: RuntimeDir,
    connection: Connection,
}

#[derive(Clone, Debug)]
pub(crate) struct Connection {
    ipc: PathBuf,
    wayland: PathBuf,
    output: String,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Window {
    pub id: u64,
    pub pid: u32,
    pub focused: bool,
    pub floating: bool,
    pub session: Option<u64>,
    pub app_id: String,
    pub title: String,
}

impl Host {
    pub(crate) fn start(
        runtime: &Path,
        parent_socket: &Path,
        dimensions: (u32, u32),
    ) -> io::Result<Self> {
        let (width, height) = dimensions;
        if !runtime.is_absolute()
            || !parent_socket.is_absolute()
            || width == 0
            || height == 0
            || width > i32::MAX as u32
            || height > i32::MAX as u32
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "nested Sway requires absolute runtime and parent socket paths and a valid mode",
            ));
        }
        SocketAddr::from_pathname(parent_socket)?;

        let runtime = RuntimeDir::create(runtime)?;
        let config = runtime.0.join("sway.conf");
        let ipc = runtime.0.join("ipc");
        SocketAddr::from_pathname(runtime.0.join("wayland-31"))?;
        fs::write(
            &config,
            format!("xwayland disable\nswaybg_command -\noutput * mode --custom {width}x{height} scale 1\n"),
        )?;
        let mut sway = RunningChild(
            native_tool("sway")
                .arg("-c")
                .arg(&config)
                .env("XDG_RUNTIME_DIR", &runtime.0)
                .env("WAYLAND_DISPLAY", parent_socket)
                .env("SWAYSOCK", &ipc)
                .env("WLR_BACKENDS", "wayland")
                .env("WLR_WL_OUTPUTS", "1")
                .spawn()?,
        );
        let deadline = Instant::now() + STARTUP_TIMEOUT;
        let mut observed = "Wayland socket not found".to_owned();
        loop {
            if let Some(status) = sway.0.try_wait()? {
                return Err(io::Error::other(format!(
                    "nested Sway exited with {status}"
                )));
            }
            if let Some(wayland) = runtime.wayland_socket()? {
                match request::<Vec<Output>>(&ipc, GET_OUTPUTS, "") {
                    Ok(outputs) => {
                        if let Some(output) = verified_output(&outputs, dimensions) {
                            return Ok(Self {
                                _sway: sway,
                                _runtime: runtime,
                                connection: Connection {
                                    ipc,
                                    wayland,
                                    output: output.to_owned(),
                                },
                            });
                        }
                        observed = format!("outputs {outputs:?}");
                    }
                    Err(err)
                        if matches!(
                            err.kind(),
                            io::ErrorKind::NotFound
                                | io::ErrorKind::ConnectionRefused
                                | io::ErrorKind::TimedOut
                        ) =>
                    {
                        observed = format!("IPC at {}: {err}", ipc.display());
                    }
                    Err(err) => return Err(err),
                }
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!(
                        "nested Sway did not report one active {width}x{height} output at scale 1 ({observed})"
                    ),
                ));
            }
            thread::sleep(RETRY_INTERVAL);
        }
    }

    pub(crate) fn connection(&self) -> Connection {
        self.connection.clone()
    }
}

impl Connection {
    pub(crate) fn wayland(&self) -> &Path {
        &self.wayland
    }

    pub(crate) fn windows(&self) -> io::Result<Vec<Window>> {
        let tree: TreeNode = request(&self.ipc, GET_TREE, "")?;
        let mut windows = Vec::new();
        tree.collect_windows(None, false, &mut windows);
        Ok(windows)
    }

    pub(crate) fn focus(&self, id: u64, fullscreen: bool) -> io::Result<()> {
        // Only one window per workspace can be fullscreen. Reveal the chosen window in a group.
        self.command(
            id,
            if fullscreen {
                "fullscreen enable, focus"
            } else {
                "focus"
            },
        )
    }

    pub(crate) fn close(&self, id: u64) -> io::Result<()> {
        self.command(id, "kill")
    }

    pub(crate) fn place(&self, window: &Window, session: u64, fullscreen: bool) -> io::Result<()> {
        if window.session == Some(session) {
            return if fullscreen {
                self.command(window.id, "fullscreen enable")
            } else {
                Ok(())
            };
        }
        let suffix = if fullscreen {
            ", fullscreen enable"
        } else {
            ""
        };
        self.command(
            window.id,
            &format!("move container to workspace armada-{session}{suffix}"),
        )
    }

    pub(crate) fn capture(&self) -> io::Result<Vec<u8>> {
        let runtime = self.wayland.parent().expect("nested socket has a runtime");
        let capture_path = runtime.join(format!("capture-{}", next_name()));
        let mut capture = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&capture_path)?;
        fs::remove_file(capture_path)?;
        let mut grim = RunningChild(
            native_tool("grim")
                .arg("-o")
                .arg(&self.output)
                .arg("-")
                .env("XDG_RUNTIME_DIR", runtime)
                .env("WAYLAND_DISPLAY", &self.wayland)
                .stdout(Stdio::from(capture.try_clone()?))
                .spawn()?,
        );
        let deadline = Instant::now() + CAPTURE_TIMEOUT;
        loop {
            if capture.metadata()?.len() > MAX_CAPTURE {
                return Err(invalid_data("nested Sway capture exceeds size limit"));
            }
            if let Some(status) = grim.0.try_wait()? {
                if !status.success() {
                    return Err(io::Error::other(format!("grim exited with {status}")));
                }
                break;
            }
            timeout_remaining(deadline)?;
            thread::sleep(RETRY_INTERVAL);
        }
        capture.seek(SeekFrom::Start(0))?;
        let mut png = Vec::new();
        capture.take(MAX_CAPTURE + 1).read_to_end(&mut png)?;
        if png.len() as u64 > MAX_CAPTURE || !png.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err(invalid_data(
                "grim did not return a PNG within the size limit",
            ));
        }
        Ok(png)
    }

    fn command(&self, id: u64, command: &str) -> io::Result<()> {
        let payload = format!("[con_id={id}] {command}");
        let replies: Vec<CommandReply> = request(&self.ipc, RUN_COMMAND, &payload)?;
        if replies.is_empty() {
            return Err(invalid_data("nested Sway returned no command results"));
        }
        for reply in replies {
            if !reply.success {
                return Err(io::Error::other(
                    reply
                        .error
                        .unwrap_or_else(|| "nested Sway command failed".into()),
                ));
            }
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct CommandReply {
    success: bool,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Output {
    name: String,
    active: bool,
    current_mode: Option<Mode>,
    scale: f64,
}

#[derive(Debug, Deserialize)]
struct Mode {
    width: u32,
    height: u32,
}

fn verified_output(outputs: &[Output], dimensions: (u32, u32)) -> Option<&str> {
    let mut active = outputs.iter().filter(|output| output.active);
    let output = active.next()?;
    let mode = output.current_mode.as_ref()?;
    (active.next().is_none()
        && output.scale == 1.0
        && (mode.width, mode.height) == dimensions
        && !output.name.is_empty())
    .then_some(output.name.as_str())
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum NodeType {
    Workspace,
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct TreeNode {
    id: u64,
    #[serde(rename = "type")]
    kind: NodeType,
    pid: Option<u32>,
    focused: bool,
    app_id: Option<String>,
    name: Option<String>,
    #[serde(default)]
    nodes: Vec<TreeNode>,
    #[serde(default)]
    floating_nodes: Vec<TreeNode>,
}

impl TreeNode {
    fn collect_windows(self, mut session: Option<u64>, floating: bool, windows: &mut Vec<Window>) {
        if matches!(self.kind, NodeType::Workspace) {
            session = self
                .name
                .as_deref()
                .and_then(|name| name.strip_prefix("armada-"))
                .and_then(|id| id.parse().ok());
        }
        if let Some(pid) = self.pid.filter(|pid| *pid != 0) {
            windows.push(Window {
                id: self.id,
                pid,
                focused: self.focused,
                floating,
                session,
                app_id: self.app_id.unwrap_or_default(),
                title: self.name.unwrap_or_default(),
            });
        }
        for child in self.nodes {
            child.collect_windows(session, floating, windows);
        }
        for child in self.floating_nodes {
            child.collect_windows(session, true, windows);
        }
    }
}

#[repr(C)]
struct UnixAddress {
    family: c_ushort,
    path: [u8; 108],
}

unsafe extern "C" {
    fn socket(domain: c_int, kind: c_int, protocol: c_int) -> c_int;
    fn connect(fd: c_int, address: *const UnixAddress, len: c_uint) -> c_int;
}

fn connect_ipc(path: &Path) -> io::Result<UnixStream> {
    const AF_UNIX: c_ushort = 1;
    const SOCK_STREAM: c_int = 1;
    const SOCK_CLOEXEC: c_int = 0o2000000;
    SocketAddr::from_pathname(path)?;
    let bytes = path.as_os_str().as_bytes();
    let mut address = UnixAddress {
        family: AF_UNIX,
        path: [0; 108],
    };
    address.path[..bytes.len()].copy_from_slice(bytes);
    // A nonblocking connect fails instead of hanging when a wedged Sway fills its backlog.
    let fd = unsafe { socket(AF_UNIX.into(), SOCK_STREAM | SOCK_CLOEXEC, 0) };
    if fd == -1 {
        return Err(io::Error::last_os_error());
    }
    // socket returned a fresh descriptor, now owned by the stream.
    let stream = unsafe { UnixStream::from_raw_fd(fd) };
    stream.set_nonblocking(true)?;
    // Linux sockaddr_un has a native-endian family followed by a NUL-terminated path.
    if unsafe {
        connect(
            stream.as_raw_fd(),
            &address,
            size_of::<UnixAddress>() as c_uint,
        )
    } == -1
    {
        return Err(ipc_io_error(io::Error::last_os_error()));
    }
    stream.set_nonblocking(false)?;
    Ok(stream)
}

fn request<T: DeserializeOwned>(ipc: &Path, kind: u32, payload: &str) -> io::Result<T> {
    let deadline = Instant::now() + IPC_TIMEOUT;
    let mut stream = connect_ipc(ipc)?;
    let length = u32::try_from(payload.len()).map_err(|_| invalid_data("IPC request too large"))?;
    let mut message = Vec::with_capacity(14 + payload.len());
    message.extend_from_slice(MAGIC);
    message.extend_from_slice(&length.to_ne_bytes());
    message.extend_from_slice(&kind.to_ne_bytes());
    message.extend_from_slice(payload.as_bytes());
    let mut bytes = message.as_slice();
    while !bytes.is_empty() {
        stream.set_write_timeout(Some(timeout_remaining(deadline)?))?;
        match stream.write(bytes) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(n) => bytes = &bytes[n..],
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(ipc_io_error(err)),
        }
    }
    let mut header = [0; 14];
    read_ipc(&mut stream, &mut header, deadline)?;
    if &header[..6] != MAGIC || u32::from_ne_bytes(header[10..14].try_into().unwrap()) != kind {
        return Err(invalid_data("unexpected nested Sway IPC reply header"));
    }
    let length = u32::from_ne_bytes(header[6..10].try_into().unwrap()) as usize;
    if length > MAX_REPLY {
        return Err(invalid_data("nested Sway IPC reply exceeds size limit"));
    }
    let mut payload = vec![0; length];
    read_ipc(&mut stream, &mut payload, deadline)?;
    serde_json::from_slice(&payload).map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))
}

fn read_ipc(stream: &mut UnixStream, mut bytes: &mut [u8], deadline: Instant) -> io::Result<()> {
    while !bytes.is_empty() {
        stream.set_read_timeout(Some(timeout_remaining(deadline)?))?;
        match stream.read(bytes) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => bytes = &mut bytes[n..],
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(ipc_io_error(err)),
        }
    }
    Ok(())
}

fn timeout_remaining(deadline: Instant) -> io::Result<Duration> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|time| !time.is_zero())
        .ok_or_else(|| io::ErrorKind::TimedOut.into())
}

fn ipc_io_error(err: io::Error) -> io::Error {
    if err.kind() == io::ErrorKind::WouldBlock {
        io::ErrorKind::TimedOut.into()
    } else {
        err
    }
}

fn invalid_data(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn native_tool(program: &str) -> Command {
    let mut command = Command::new(program);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .env_remove("DISPLAY")
        .env_remove("XAUTHORITY")
        .env_remove("WAYLAND_SOCKET");
    if std::env::var_os("APPIMAGE").is_some() || std::env::var_os("APPDIR").is_some() {
        command
            .env("PATH", "/usr/bin:/bin")
            .env_remove("LD_LIBRARY_PATH")
            .env_remove("LD_PRELOAD")
            .env_remove("LD_AUDIT");
    }
    command
}

fn next_name() -> u64 {
    NEXT_NAME.fetch_add(1, Ordering::Relaxed)
}

struct RuntimeDir(PathBuf);

impl RuntimeDir {
    fn create(parent: &Path) -> io::Result<Self> {
        loop {
            let path = parent.join(format!("av-{:x}-{:x}", process::id(), next_name()));
            match DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err),
            }
        }
    }

    fn wayland_socket(&self) -> io::Result<Option<PathBuf>> {
        let mut socket = None;
        for entry in fs::read_dir(&self.0)? {
            let entry = entry?;
            let name = entry.file_name();
            if name.to_str().is_some_and(|name| {
                name.strip_prefix("wayland-").is_some_and(|suffix| {
                    !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit())
                })
            }) && entry.file_type()?.is_socket()
                && socket.replace(entry.path()).is_some()
            {
                return Err(invalid_data("nested Sway created multiple Wayland sockets"));
            }
        }
        Ok(socket)
    }
}

impl Drop for RuntimeDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct RunningChild(Child);

impl Drop for RunningChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    fn exchange<T>(
        kind: u32,
        expected: &str,
        reply: impl FnOnce(UnixStream) + Send,
        client: impl FnOnce(Connection) -> T,
    ) -> T {
        let runtime = RuntimeDir::create(&std::env::temp_dir()).unwrap();
        let ipc = runtime.0.join("ipc");
        let listener = UnixListener::bind(&ipc).unwrap();
        listener.set_nonblocking(true).unwrap();
        thread::scope(|scope| {
            let server = scope.spawn(move || {
                let deadline = Instant::now() + STARTUP_TIMEOUT;
                let mut socket = loop {
                    match listener.accept() {
                        Ok((socket, _)) => break socket,
                        Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                            timeout_remaining(deadline).expect("client did not connect");
                            thread::sleep(RETRY_INTERVAL);
                        }
                        Err(err) => panic!("accepting test IPC request: {err}"),
                    }
                };
                socket.set_read_timeout(Some(IPC_TIMEOUT)).unwrap();
                let mut header = [0; 14];
                socket.read_exact(&mut header).unwrap();
                assert_eq!(&header[..6], b"i3-ipc");
                assert_eq!(&header[6..10], &(expected.len() as u32).to_ne_bytes());
                assert_eq!(&header[10..14], &kind.to_ne_bytes());
                let mut payload = vec![0; expected.len()];
                socket.read_exact(&mut payload).unwrap();
                assert_eq!(payload, expected.as_bytes());
                reply(socket);
            });
            let result = client(Connection {
                ipc,
                wayland: runtime.0.join("wayland-1"),
                output: "WL-1".into(),
            });
            server.join().unwrap();
            result
        })
    }

    fn header(socket: &mut UnixStream, kind: u32, len: usize) {
        socket.write_all(b"i3-ipc").unwrap();
        socket.write_all(&(len as u32).to_ne_bytes()).unwrap();
        socket.write_all(&kind.to_ne_bytes()).unwrap();
    }

    fn send(mut socket: UnixStream, kind: u32, json: &str) {
        header(&mut socket, kind, json.len());
        socket.write_all(json.as_bytes()).unwrap();
    }

    #[test]
    fn lists_owned_tiled_and_floating_windows() {
        let tree = r#"{"id":1,"type":"root","focused":false,"nodes":[
            {"id":2,"type":"workspace","name":"armada-9","focused":false,"nodes":[
                {"id":102,"type":"con","pid":1001,"focused":true,"app_id":"armada","name":"Armada View"}
            ],"floating_nodes":[{"id":3,"type":"floating_con","focused":false,"nodes":[
                {"id":103,"type":"con","pid":1002,"focused":false,"app_id":null,"name":null}
            ]}]}
        ]}"#;
        let windows = exchange(4, "", |socket| send(socket, 4, tree), |conn| conn.windows());
        assert_eq!(
            windows.unwrap(),
            vec![
                Window {
                    id: 102,
                    pid: 1001,
                    focused: true,
                    floating: false,
                    session: Some(9),
                    app_id: "armada".into(),
                    title: "Armada View".into()
                },
                Window {
                    id: 103,
                    pid: 1002,
                    focused: false,
                    floating: true,
                    session: Some(9),
                    app_id: String::new(),
                    title: String::new()
                },
            ]
        );
    }

    fn test_window(session: Option<u64>) -> Window {
        Window {
            id: 101,
            pid: 1001,
            focused: false,
            floating: false,
            session,
            app_id: String::new(),
            title: String::new(),
        }
    }

    #[test]
    fn reports_a_failed_fullscreen_command() {
        for (fullscreen_result, success) in [
            (r#"{"success":true}"#, true),
            (r#"{"success":false,"error":"window vanished"}"#, false),
        ] {
            let result = exchange(
                0,
                "[con_id=101] move container to workspace armada-9, fullscreen enable",
                |socket| {
                    send(
                        socket,
                        0,
                        &format!(r#"[{{"success":true}},{fullscreen_result}]"#),
                    )
                },
                |conn| conn.place(&test_window(None), 9, true),
            );
            assert_eq!(result.is_ok(), success);
        }
    }

    #[test]
    fn keeps_dialog_placement_and_focus_non_fullscreen() {
        let dialog = Window {
            floating: true,
            ..test_window(Some(3))
        };
        let ok = |socket| send(socket, 0, r#"[{"success":true}]"#);
        exchange(
            0,
            "[con_id=101] move container to workspace armada-9",
            ok,
            |conn| conn.place(&dialog, 9, false),
        )
        .unwrap();
        exchange(0, "[con_id=101] focus", ok, |conn| {
            conn.focus(dialog.id, false)
        })
        .unwrap();
    }

    #[test]
    fn fullscreen_in_the_assigned_workspace_does_not_move() {
        exchange(
            0,
            "[con_id=101] fullscreen enable",
            |socket| send(socket, 0, r#"[{"success":true}]"#),
            |conn| conn.place(&test_window(Some(9)), 9, true),
        )
        .unwrap();
    }

    #[test]
    fn rejects_wrong_reply_kind_and_oversized_payload() {
        for (kind, len) in [(3, 0), (4, MAX_REPLY + 1)] {
            let result = exchange(
                4,
                "",
                |mut socket| header(&mut socket, kind, len),
                |conn| conn.windows(),
            );
            assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidData);
        }
    }

    #[test]
    fn times_out_when_a_reply_stalls() {
        let result = exchange(
            4,
            "",
            |mut socket| {
                header(&mut socket, 4, 10);
                socket.write_all(b"{").unwrap();
                // Keep the reply open until the client times out and disconnects.
                socket
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                assert_eq!(socket.read(&mut [0]).unwrap(), 0);
            },
            |conn| conn.windows(),
        );
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::TimedOut);
    }

    #[test]
    fn requires_a_single_active_native_scale_output() {
        let json = r#"{"name":"WL-1","active":true,"current_mode":{"width":1240,"height":1080},"scale":1}"#;
        let outputs = |json: &str| serde_json::from_str::<Vec<Output>>(json).unwrap();
        let one = outputs(&format!("[{json}]"));
        assert_eq!(verified_output(&one, (1240, 1080)), Some("WL-1"));
        assert_eq!(verified_output(&one, (1280, 1080)), None);
        let two = outputs(&format!("[{json},{json}]"));
        assert_eq!(verified_output(&two, (1240, 1080)), None);
        for wrong in [
            json.replace("true", "false"),
            json.replace("\"scale\":1", "\"scale\":2"),
        ] {
            assert_eq!(
                verified_output(&outputs(&format!("[{wrong}]")), (1240, 1080)),
                None
            );
        }
    }

    #[test]
    #[ignore = "requires Sway and grim on PATH"]
    fn starts_nested_sway_and_captures_native_resolution() {
        use std::os::unix::fs::PermissionsExt;

        let runtime = RuntimeDir::create(&std::env::temp_dir()).unwrap();
        let config = runtime.0.join("parent.conf");
        fs::write(
            &config,
            "xwayland disable\noutput * mode --custom 1240x1080 scale 1\nfor_window [app_id=\".*\"] fullscreen enable\n",
        ).unwrap();
        let mut parent = RunningChild(
            native_tool("sway")
                .arg("-c")
                .arg(config)
                .env("XDG_RUNTIME_DIR", &runtime.0)
                .env("SWAYSOCK", runtime.0.join("ipc"))
                .env_remove("WAYLAND_DISPLAY")
                .env("WLR_BACKENDS", "headless")
                .env("WLR_HEADLESS_OUTPUTS", "1")
                .env("WLR_RENDERER", "pixman")
                .spawn()
                .unwrap(),
        );
        let deadline = Instant::now() + STARTUP_TIMEOUT;
        let parent_socket = loop {
            assert!(parent.0.try_wait().unwrap().is_none());
            if let Some(socket) = runtime.wayland_socket().unwrap() {
                break socket;
            }
            timeout_remaining(deadline).unwrap();
            thread::sleep(RETRY_INTERVAL);
        };

        let host = Host::start(&runtime.0, &parent_socket, (1240, 1080)).unwrap();
        let conn = host.connection();
        let nested_runtime = conn.wayland().parent().unwrap();
        assert_ne!(conn.wayland(), parent_socket);
        assert_eq!(
            fs::metadata(nested_runtime).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert!(conn.windows().unwrap().is_empty());
        let png = conn.capture().unwrap();
        let image = image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap();
        assert_eq!((image.width(), image.height()), (1240, 1080));
        drop(host);
        assert!(!nested_runtime.exists());
    }
}
