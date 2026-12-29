use std::{io, os::unix::net::UnixStream, path::Path, process::Command, thread};
use wayland_client::{
    delegate_noop, event_created_child,
    globals::{registry_queue_init, GlobalListContents},
    protocol::wl_registry,
    Connection, Dispatch, QueueHandle,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::ZwlrForeignToplevelHandleV1 as Handle,
    zwlr_foreign_toplevel_manager_v1::{self as manager, ZwlrForeignToplevelManagerV1 as Manager},
};

// R1 Firefox crashes during Wayland startup on bare Gamescope.
pub(super) fn configure<'a>(
    command: &'a mut Command,
    wayland: &Path,
    profile: &Path,
    scale: &str,
) -> &'a mut Command {
    command
        .env("WLR_BACKENDS", "wayland")
        .args([
            "/usr/bin/cage",
            "--",
            "/bin/sh",
            "-ec",
            r#"
            ln -fT -- "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" "$1"
            /usr/bin/wlr-randr --output WL-1 --scale "$2"
            exec /usr/bin/firefox --no-remote --profile "$3"
        "#,
            "firefox",
        ])
        .arg(wayland.with_extension("firefox"))
        .arg(scale)
        .arg(profile)
}

// Closing Cage itself disconnects Firefox before it can save its session.
pub(crate) fn close(wayland: &Path, token: &str) {
    let path = wayland.with_extension("firefox");
    let token = token.to_owned();
    thread::spawn(move || {
        if let Err(err) = request_close(&path, &token) {
            eprintln!("armada-view: closing Firefox: {err}");
        }
    });
}

fn request_close(path: &Path, token: &str) -> io::Result<()> {
    let stream = UnixStream::connect(path)?;
    let pid = super::peer_pid(&stream)?;
    if crate::session::process_token(pid as u32).as_deref() != Some(token) {
        return Err(io::Error::other("Firefox compositor changed"));
    }
    let conn = Connection::from_socket(stream).map_err(io::Error::other)?;
    let (globals, mut queue) = registry_queue_init::<Close>(&conn).map_err(io::Error::other)?;
    let _manager: Manager = globals
        .bind(&queue.handle(), 1..=1, ())
        .map_err(io::Error::other)?;
    queue.roundtrip(&mut Close).map_err(io::Error::other)?;
    queue
        .roundtrip(&mut Close)
        .map(|_| ())
        .map_err(io::Error::other)
}

struct Close;
delegate_noop!(Close: ignore Handle);

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Close {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<Manager, ()> for Close {
    event_created_child!(Close, Manager, [manager::EVT_TOPLEVEL_OPCODE => (Handle, ())]);

    fn event(
        _: &mut Self,
        _: &Manager,
        event: manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let manager::Event::Toplevel { toplevel } = event {
            toplevel.close();
        }
    }
}
