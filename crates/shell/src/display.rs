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

pub(super) fn output_size() -> Option<Size> {
    // An inherited socket is a one-shot connection reserved for iced.
    if std::env::var_os("WAYLAND_SOCKET").is_some() {
        return None;
    }
    let connection = Connection::connect_to_env().ok()?;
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
    logical_size(&state.outputs.info(&output)?)
}

fn logical_size(info: &OutputInfo) -> Option<Size> {
    if let Some((width, height)) = info.logical_size.filter(|&(w, h)| w > 0 && h > 0) {
        return Some(Size::new(width as f32, height as f32));
    }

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
    Some(Size::new(width as f32 / scale, height as f32 / scale))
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
