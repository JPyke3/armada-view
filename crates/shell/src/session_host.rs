use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::net::{self, AddressFamily, SocketAddrUnix, SocketFlags, SocketType};
use std::cell::RefCell;
use std::fs::{self, DirBuilder, File};
use std::io::{self, Read};
use std::os::unix::{fs::DirBuilderExt, net::UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use wayland_client::backend::{InvalidId, WaylandError};
use wayland_client::protocol::{wl_callback, wl_registry};
use wayland_client::{
    Connection as Wayland, Dispatch, DispatchError, EventQueue, Proxy, QueueHandle, WEnum,
};

macro_rules! protocol {
    ($name:ident, $xml:literal) => {
        #[allow(dead_code, unused_imports)]
        mod $name {
            use wayland_client;

            mod __interfaces {
                use wayland_client::backend as wayland_backend;
                wayland_scanner::generate_interfaces!($xml);
            }
            use self::__interfaces::*;
            wayland_scanner::generate_client_code!($xml);
        }
    };
}

protocol!(armada, "protocol/armada-session-manager-v1.xml");
protocol!(gamescope, "protocol/gamescope-control-v3.xml");

use armada::armada_session_manager_v1::{ArmadaSessionManagerV1, Event as SessionEvent, Request};
use gamescope::gamescope_control::{Event as ControlEvent, GamescopeControl, ScreenshotType};

const IPC_TIMEOUT: Duration = Duration::from_millis(500);
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(1);
const MAX_SNAPSHOT_BYTES: usize = 4 * 1024 * 1024;
const MAX_CAPTURE_BYTES: u64 = 32 * 1024 * 1024;

pub(crate) struct Connection {
    wayland: PathBuf,
    manager: ArmadaSessionManagerV1,
    control: Option<GamescopeControl>,
    client: RefCell<Client>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Window {
    pub id: u64,
    pub pid: u32,
    pub focused: bool,
    pub floating: bool,
    pub app_id: String,
    pub title: String,
}

impl Connection {
    pub(crate) fn connect(wayland: &Path) -> io::Result<Self> {
        if !wayland.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the verified Gamescope socket path must be absolute",
            ));
        }
        let address = SocketAddrUnix::new(wayland)?;
        let fd = net::socket_with(
            AddressFamily::UNIX,
            SocketType::STREAM,
            SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
            None,
        )?;
        net::connect(&fd, &address)?;
        let conn = Wayland::from_socket(UnixStream::from(fd)).map_err(io::Error::other)?;
        let queue = conn.new_event_queue();
        let handle = queue.handle();
        let registry = conn.display().get_registry(&handle, ());
        let mut client = Client {
            conn,
            queue,
            events: Events::default(),
        };
        let deadline = Instant::now() + IPC_TIMEOUT;
        client.roundtrip(deadline)?;
        let name = client.events.manager_name.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::Unsupported,
                "the verified Gamescope socket does not advertise armada_session_manager_v1",
            )
        })?;
        let manager = registry.bind(name, 1, &handle, ());
        let control = client
            .events
            .control_name
            .map(|name| registry.bind(name, 3, &handle, ()));
        client.roundtrip(deadline)?;
        Ok(Self {
            wayland: wayland.to_owned(),
            manager,
            control,
            client: RefCell::new(client),
        })
    }

    pub(crate) fn wayland(&self) -> &Path {
        &self.wayland
    }

    pub(crate) fn windows(&self) -> io::Result<Vec<Window>> {
        let mut client = self.client.borrow_mut();
        let deadline = Instant::now() + IPC_TIMEOUT;
        let done = |events: &Events| events.snapshot.as_ref().is_some_and(|list| list.done);
        // A timed-out list has no serial. Drain its reply before sending another request.
        if client.events.snapshot.is_some() {
            client.wait(deadline, done)?;
            client.events.snapshot = None;
        }
        self.manager
            .send_request(Request::List {})
            .map_err(dead_object)?;
        client.events.snapshot = Some(Snapshot::default());
        client.wait(deadline, done)?;
        let snapshot = client.events.snapshot.take().unwrap();
        if snapshot.bytes > MAX_SNAPSHOT_BYTES {
            return Err(invalid_data("Gamescope window list exceeds size limit"));
        }
        Ok(snapshot.windows)
    }

    pub(crate) fn present(&self, id: u64, reserved_bottom: u32) -> io::Result<()> {
        self.command(Request::Present {
            window: window_id(id)?,
            reserved_bottom,
        })
    }

    pub(crate) fn close(&self, id: u64) -> io::Result<()> {
        self.command(Request::Close {
            window: window_id(id)?,
        })
    }

    fn command(&self, request: Request<'_>) -> io::Result<()> {
        let mut client = self.client.borrow_mut();
        self.manager.send_request(request).map_err(dead_object)?;
        client.roundtrip(Instant::now() + IPC_TIMEOUT)
    }

    pub(crate) fn capture(&self) -> io::Result<Vec<u8>> {
        let control = self.control.as_ref().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::Unsupported,
                "the verified Gamescope socket does not support screenshots",
            )
        })?;
        let capture =
            CaptureDir::new(self.wayland.parent().expect("absolute socket has a parent"))?;
        let path = capture.0.join("screen.png");
        let wire_path = path.to_str().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "screenshot path is not UTF-8")
        })?;
        let mut client = self.client.borrow_mut();
        control
            .send_request(gamescope::gamescope_control::Request::TakeScreenshot {
                path: wire_path.to_owned(),
                _type: WEnum::Value(ScreenshotType::ScreenBuffer),
                flags: 0,
            })
            .map_err(dead_object)?;
        client.events.capture_path = Some(wire_path.to_owned());
        let result = client.wait(Instant::now() + CAPTURE_TIMEOUT, |events| {
            events.capture_path.is_none()
        });
        client.events.capture_path = None;
        result?;
        let mut png = Vec::new();
        File::open(path)?
            .take(MAX_CAPTURE_BYTES + 1)
            .read_to_end(&mut png)?;
        if png.len() as u64 > MAX_CAPTURE_BYTES || !png.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err(invalid_data(
                "Gamescope did not return a PNG within the size limit",
            ));
        }
        Ok(png)
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.manager.destroy();
        let _ = self.client.get_mut().queue.flush();
    }
}

struct Client {
    conn: Wayland,
    queue: EventQueue<Events>,
    events: Events,
}

impl Client {
    fn roundtrip(&mut self, deadline: Instant) -> io::Result<()> {
        let done = Arc::new(AtomicBool::new(false));
        self.conn.display().sync(&self.queue.handle(), done.clone());
        self.wait(deadline, |_| done.load(Ordering::Relaxed))
    }

    fn wait(&mut self, deadline: Instant, done: impl Fn(&Events) -> bool) -> io::Result<()> {
        loop {
            self.queue
                .dispatch_pending(&mut self.events)
                .map_err(|err| match err {
                    DispatchError::Backend(err) => wayland_error(err),
                    err => io::Error::new(io::ErrorKind::InvalidData, err),
                })?;
            if done(&self.events) {
                return Ok(());
            }
            let mut interests = PollFlags::IN;
            match self.queue.flush() {
                Ok(()) => {}
                Err(WaylandError::Io(err)) if err.kind() == io::ErrorKind::WouldBlock => {
                    interests |= PollFlags::OUT;
                }
                Err(err) => return Err(wayland_error(err)),
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            let timeout = Timespec::try_from(left).expect("short Wayland deadline");
            let Some(guard) = self.queue.prepare_read() else {
                continue;
            };
            let mut fds = [PollFd::from_borrowed_fd(guard.connection_fd(), interests)];
            match poll(&mut fds, Some(&timeout)) {
                Ok(0) => return Err(io::ErrorKind::TimedOut.into()),
                Ok(_)
                    if fds[0]
                        .revents()
                        .intersects(PollFlags::IN | PollFlags::HUP | PollFlags::ERR) =>
                {
                    match guard.read() {
                        Ok(_) => {}
                        Err(WaylandError::Io(err))
                            if matches!(
                                err.kind(),
                                io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                            ) => {}
                        Err(err) => return Err(wayland_error(err)),
                    }
                }
                Ok(_) => {}
                Err(rustix::io::Errno::INTR) => continue,
                Err(err) => return Err(err.into()),
            }
        }
    }
}

#[derive(Default)]
struct Events {
    manager_name: Option<u32>,
    control_name: Option<u32>,
    snapshot: Option<Snapshot>,
    capture_path: Option<String>,
}

#[derive(Default)]
struct Snapshot {
    windows: Vec<Window>,
    bytes: usize,
    done: bool,
}

impl Dispatch<wl_registry::WlRegistry, ()> for Events {
    fn event(
        state: &mut Self,
        _: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Wayland,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => {
                if interface == ArmadaSessionManagerV1::interface().name && version >= 1 {
                    state.manager_name = Some(name);
                } else if interface == GamescopeControl::interface().name && version >= 3 {
                    state.control_name = Some(name);
                }
            }
            wl_registry::Event::GlobalRemove { name } => {
                if state.manager_name == Some(name) {
                    state.manager_name = None;
                }
                if state.control_name == Some(name) {
                    state.control_name = None;
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_callback::WlCallback, Arc<AtomicBool>> for Events {
    fn event(
        _: &mut Self,
        _: &wl_callback::WlCallback,
        _: wl_callback::Event,
        done: &Arc<AtomicBool>,
        _: &Wayland,
        _: &QueueHandle<Self>,
    ) {
        done.store(true, Ordering::Relaxed);
    }
}

impl Dispatch<ArmadaSessionManagerV1, ()> for Events {
    fn event(
        state: &mut Self,
        _: &ArmadaSessionManagerV1,
        event: SessionEvent,
        _: &(),
        _: &Wayland,
        _: &QueueHandle<Self>,
    ) {
        let Some(snapshot) = state.snapshot.as_mut().filter(|list| !list.done) else {
            return;
        };
        match event {
            SessionEvent::Window {
                id,
                pid,
                flags,
                app_id,
                title,
            } => {
                snapshot.bytes = snapshot
                    .bytes
                    .saturating_add(size_of::<Window>() + app_id.len() + title.len());
                if snapshot.bytes <= MAX_SNAPSHOT_BYTES {
                    snapshot.windows.push(Window {
                        id: u64::from(id),
                        pid,
                        focused: flags & 1 != 0,
                        floating: flags & 2 != 0,
                        app_id,
                        title,
                    });
                }
            }
            SessionEvent::Done => snapshot.done = true,
        }
    }
}

impl Dispatch<GamescopeControl, ()> for Events {
    fn event(
        state: &mut Self,
        _: &GamescopeControl,
        event: ControlEvent,
        _: &(),
        _: &Wayland,
        _: &QueueHandle<Self>,
    ) {
        // Gamescope broadcasts completion for all screenshot clients, not just the requester.
        if let ControlEvent::ScreenshotTaken { path } = event {
            if state.capture_path.as_deref() == Some(path.as_str()) {
                state.capture_path = None;
            }
        }
    }
}

fn window_id(id: u64) -> io::Result<u32> {
    u32::try_from(id).map_err(|err| io::Error::new(io::ErrorKind::InvalidInput, err))
}

fn dead_object(err: InvalidId) -> io::Error {
    io::Error::new(io::ErrorKind::BrokenPipe, err)
}

fn wayland_error(err: WaylandError) -> io::Error {
    match err {
        WaylandError::Io(err) => err,
        err => io::Error::new(io::ErrorKind::InvalidData, err),
    }
}

fn invalid_data(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

struct CaptureDir(PathBuf);

impl CaptureDir {
    fn new(parent: &Path) -> io::Result<Self> {
        static NEXT_CAPTURE: AtomicU64 = AtomicU64::new(0);
        loop {
            let number = NEXT_CAPTURE.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!("armada-capture-{}-{number}", std::process::id()));
            match DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err),
            }
        }
    }
}

impl Drop for CaptureDir {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("screen.png"));
        let _ = fs::remove_dir(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::os::unix::net::UnixListener;
    use std::thread;

    const MANAGER: &str = "armada_session_manager_v1";
    const CONTROL: &str = "gamescope_control";
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfixture";

    fn exercise(server: impl FnOnce(Peer) + Send, client: impl FnOnce(&Path)) {
        let dir = CaptureDir::new(&std::env::temp_dir()).unwrap();
        let path = dir.0.join("wayland-1");
        let listener = UnixListener::bind(&path).unwrap();
        let timeout = Duration::from_secs(3);
        thread::scope(|scope| {
            scope.spawn(move || {
                let mut fds = [PollFd::new(&listener, PollFlags::IN)];
                assert_eq!(
                    poll(&mut fds, Some(&timeout.try_into().unwrap())).unwrap(),
                    1
                );
                let (stream, _) = listener.accept().unwrap();
                stream.set_read_timeout(Some(timeout)).unwrap();
                stream.set_write_timeout(Some(timeout)).unwrap();
                server(Peer(stream));
            });
            client(&path);
        });
        fs::remove_file(path).unwrap();
    }

    fn ints(values: &[u32]) -> Vec<u8> {
        values.iter().flat_map(|x| x.to_ne_bytes()).collect()
    }

    fn uint(bytes: &[u8]) -> u32 {
        u32::from_ne_bytes(bytes[..4].try_into().unwrap())
    }

    fn put_string(body: &mut Vec<u8>, s: &str) {
        body.extend(ints(&[(s.len() + 1) as u32]));
        body.extend(s.as_bytes());
        body.resize((body.len() + 1).next_multiple_of(4), 0);
    }

    struct Peer(UnixStream);

    impl Peer {
        fn request(&mut self, object: u32, opcode: u16) -> Vec<u8> {
            let mut header = [0; 8];
            self.0.read_exact(&mut header).unwrap();
            let size_op = uint(&header[4..]);
            assert_eq!((uint(&header), size_op as u16), (object, opcode));
            let mut body = vec![0; (size_op >> 16) as usize - 8];
            self.0.read_exact(&mut body).unwrap();
            body
        }

        fn message(object: u32, opcode: u16, body: &[u8]) -> Vec<u8> {
            let mut bytes = ints(&[object, ((body.len() as u32 + 8) << 16) | u32::from(opcode)]);
            bytes.extend(body);
            bytes
        }

        fn event(&mut self, object: u32, opcode: u16, body: &[u8]) {
            self.0
                .write_all(&Self::message(object, opcode, body))
                .unwrap();
        }

        fn sync_done(&mut self, callback: u32) {
            let mut reply = Self::message(callback, 0, &ints(&[0]));
            reply.extend(Self::message(1, 1, &ints(&[callback])));
            self.0.write_all(&reply).unwrap();
        }

        fn initial_globals(&mut self, globals: &[(&str, u32)]) -> u32 {
            let registry = uint(&self.request(1, 1));
            let callback = uint(&self.request(1, 0));
            for (index, &(interface, version)) in globals.iter().enumerate() {
                let mut body = ints(&[(index + 100) as u32]);
                put_string(&mut body, interface);
                body.extend(ints(&[version]));
                self.event(registry, 0, &body);
            }
            self.sync_done(callback);
            registry
        }

        fn bind(&mut self, registry: u32, name: u32, interface: &str, version: u32) -> u32 {
            let body = self.request(registry, 0);
            let mut expected = ints(&[name]);
            put_string(&mut expected, interface);
            expected.extend(ints(&[version]));
            assert_eq!(&body[..body.len() - 4], expected);
            uint(&body[body.len() - 4..])
        }

        fn sync(&mut self) {
            let callback = uint(&self.request(1, 0));
            self.sync_done(callback);
        }

        fn window(&mut self, manager: u32, id: u32, flags: u32, app_id: &str, title: &str) {
            let mut body = ints(&[id, 500, flags]);
            put_string(&mut body, app_id);
            put_string(&mut body, title);
            self.event(manager, 0, &body);
        }
    }

    #[test]
    fn lists_presents_and_closes_on_one_manager() {
        fn requires_send<T: Send>() {}
        requires_send::<Connection>();
        exercise(
            |mut peer| {
                let registry = peer.initial_globals(&[(MANAGER, 1), (CONTROL, 2)]);
                let manager = peer.bind(registry, 100, MANAGER, 1);
                peer.sync();
                assert!(peer.request(manager, 1).is_empty());
                peer.window(manager, u32::MAX, 1 | (1 << 31), "armada", "Armada View");
                peer.window(manager, 42, 2, "", "Dialog");
                peer.event(manager, 1, &[]);
                assert_eq!(peer.request(manager, 2), ints(&[u32::MAX, 64]));
                peer.sync();
                assert_eq!(peer.request(manager, 3), ints(&[42]));
                peer.sync();
                assert!(peer.request(manager, 1).is_empty());
                peer.event(manager, 1, &[]);
                assert!(peer.request(manager, 0).is_empty());
            },
            |path| {
                let conn = Connection::connect(path).unwrap();
                assert_eq!(conn.wayland(), path);
                assert_eq!(
                    conn.capture().unwrap_err().kind(),
                    io::ErrorKind::Unsupported
                );
                assert_eq!(
                    conn.windows().unwrap(),
                    vec![
                        Window {
                            id: u64::from(u32::MAX),
                            pid: 500,
                            focused: true,
                            floating: false,
                            app_id: "armada".into(),
                            title: "Armada View".into()
                        },
                        Window {
                            id: 42,
                            pid: 500,
                            focused: false,
                            floating: true,
                            app_id: "".into(),
                            title: "Dialog".into()
                        },
                    ]
                );
                assert_eq!(
                    conn.close(u64::MAX).unwrap_err().kind(),
                    io::ErrorKind::InvalidInput
                );
                conn.present(u64::from(u32::MAX), 64).unwrap();
                conn.close(42).unwrap();
                assert!(conn.windows().unwrap().is_empty());
            },
        );
    }

    #[test]
    fn rejects_a_compositor_without_the_session_manager() {
        exercise(
            |mut peer| {
                peer.initial_globals(&[(CONTROL, 6)]);
            },
            |path| {
                assert_eq!(
                    Connection::connect(path).err().unwrap().kind(),
                    io::ErrorKind::Unsupported
                )
            },
        );
    }

    #[test]
    fn connect_times_out_when_the_compositor_does_not_reply() {
        exercise(
            |mut peer| {
                peer.request(1, 1);
                peer.request(1, 0);
                assert_eq!(peer.0.read(&mut [0]).unwrap(), 0);
            },
            |path| {
                assert_eq!(
                    Connection::connect(path).err().unwrap().kind(),
                    io::ErrorKind::TimedOut
                )
            },
        );
    }

    #[test]
    fn waits_for_done_and_does_not_reuse_a_timed_out_snapshot() {
        exercise(
            |mut peer| {
                let registry = peer.initial_globals(&[(MANAGER, 1)]);
                let manager = peer.bind(registry, 100, MANAGER, 1);
                peer.sync();
                assert!(peer.request(manager, 1).is_empty());
                peer.window(manager, 5, 0, "old", "Old");
                assert_eq!(peer.request(manager, 2), ints(&[7, 0]));
                peer.event(manager, 1, &[]);
                peer.sync();
                assert!(peer.request(manager, 1).is_empty());
                peer.window(manager, 7, 1, "new", "New");
                peer.event(manager, 1, &[]);
                assert!(peer.request(manager, 0).is_empty());
            },
            |path| {
                let conn = Connection::connect(path).unwrap();
                assert_eq!(conn.windows().unwrap_err().kind(), io::ErrorKind::TimedOut);
                conn.present(7, 0).unwrap();
                let windows = conn.windows().unwrap();
                assert_eq!(
                    windows.iter().map(|window| window.id).collect::<Vec<_>>(),
                    [7]
                );
            },
        );
    }

    #[test]
    fn captures_only_after_the_matching_screenshot_event() {
        for matching_event in [true, false] {
            exercise(
                move |mut peer| {
                    let registry = peer.initial_globals(&[(MANAGER, 1), (CONTROL, 6)]);
                    let manager = peer.bind(registry, 100, MANAGER, 1);
                    let control = peer.bind(registry, 101, CONTROL, 3);
                    peer.sync();
                    let body = peer.request(control, 2);
                    let string_len = uint(&body) as usize;
                    let path = std::str::from_utf8(&body[4..4 + string_len - 1]).unwrap();
                    assert!(Path::new(path).is_absolute());
                    assert_eq!(&body[4 + string_len.next_multiple_of(4)..], ints(&[4, 0]));
                    fs::write(path, PNG).unwrap();
                    let mut body = Vec::new();
                    put_string(
                        &mut body,
                        if matching_event {
                            path
                        } else {
                            "/elsewhere.png"
                        },
                    );
                    peer.event(control, 2, &body);
                    assert!(peer.request(manager, 0).is_empty());
                    assert!(!Path::new(path).exists());
                },
                |path| {
                    let conn = Connection::connect(path).unwrap();
                    if matching_event {
                        assert_eq!(conn.capture().unwrap(), PNG);
                    } else {
                        assert_eq!(conn.capture().unwrap_err().kind(), io::ErrorKind::TimedOut);
                    }
                },
            );
        }
    }
}
