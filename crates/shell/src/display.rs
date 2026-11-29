use iced::Size;
use smithay_client_toolkit::{
    delegate_output, delegate_registry,
    output::{OutputHandler, OutputInfo, OutputState},
    reexports::client::{
        globals::registry_queue_init,
        protocol::wl_output::{Transform, WlOutput},
        Connection, QueueHandle,
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
};
use std::{os::unix::net::UnixStream, path::Path};

pub(super) struct OutputSize {
    pub logical: Size,
    pub pixels: (u32, u32),
}

pub(super) fn output_size() -> Option<OutputSize> {
    // An inherited socket is a one-shot connection reserved for iced.
    if std::env::var_os("WAYLAND_SOCKET").is_some() {
        return None;
    }
    read_output(Connection::connect_to_env().ok()?)
}

pub(super) fn output_size_on(socket: &Path) -> Option<OutputSize> {
    read_output(Connection::from_socket(UnixStream::connect(socket).ok()?).ok()?)
}

fn read_output(connection: Connection) -> Option<OutputSize> {
    let (globals, mut queue) = registry_queue_init(&connection).ok()?;
    let mut state = Display {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &queue.handle()),
    };
    queue.roundtrip(&mut state).ok()?;

    let mut outputs = state.outputs.outputs();
    let output = outputs.next()?;
    if outputs.next().is_some() {
        return None;
    }
    sizes(&state.outputs.info(&output)?)
}

fn sizes(info: &OutputInfo) -> Option<OutputSize> {
    let mode = info.modes.iter().find(|mode| mode.current)?;
    let (width, height) = mode.dimensions;
    if width <= 0 || height <= 0 || info.scale_factor <= 0 {
        return None;
    }
    let (width, height) = match info.transform {
        Transform::_90 | Transform::_270 | Transform::Flipped90 | Transform::Flipped270 => {
            (height, width)
        }
        _ => (width, height),
    };
    let scale = info.scale_factor as f32;
    let logical = info
        .logical_size
        .filter(|&(w, h)| w > 0 && h > 0)
        .map_or_else(
            || Size::new(width as f32 / scale, height as f32 / scale),
            |(w, h)| Size::new(w as f32, h as f32),
        );
    Some(OutputSize {
        logical,
        pixels: (width as u32, height as u32),
    })
}

struct Display {
    registry: RegistryState,
    outputs: OutputState,
}

impl ProvidesRegistryState for Display {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }

    registry_handlers![OutputState];
}

impl OutputHandler for Display {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}
}

delegate_registry!(Display);
delegate_output!(Display);
