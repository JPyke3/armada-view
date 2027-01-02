use smithay_client_toolkit::{
    delegate_layer, delegate_pointer, delegate_registry, delegate_seat, delegate_touch,
    reexports::{
        calloop::{
            ping::{make_ping, Ping, PingSource},
            EventLoop,
        },
        calloop_wayland_source::WaylandSource,
        client::{
            delegate_noop,
            globals::registry_queue_init,
            protocol::{
                wl_buffer::WlBuffer, wl_compositor::WlCompositor, wl_pointer::WlPointer,
                wl_region::WlRegion, wl_seat::WlSeat, wl_shm, wl_surface::WlSurface,
                wl_touch::WlTouch,
            },
            Connection, EventQueue, Proxy, QueueHandle,
        },
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        pointer::{PointerData, PointerEvent, PointerEventKind, PointerHandler},
        touch::{TouchData, TouchHandler},
        Capability, SeatHandler, SeatState,
    },
    shell::{
        wlr_layer::{
            Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
            LayerSurfaceConfigure,
        },
        WaylandSurface,
    },
    shm::{raw::RawPool, Shm},
};
use std::{
    collections::HashMap,
    io,
    os::unix::net::UnixStream,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread::{self, JoinHandle},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Home,
    Overview,
}

pub(super) struct Bar {
    height: u32,
    visible: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    wake: Ping,
    worker: Option<JoinHandle<()>>,
}

impl Bar {
    // `emit` runs inline on the Wayland thread and must not block.
    pub(super) fn start(
        wayland: &Path,
        pixels: (u32, u32),
        emit: impl Fn(Action) + Send + 'static,
    ) -> io::Result<Self> {
        let geometry = Geometry::for_panel(pixels)?;
        let height = geometry.height as u32;
        let conn =
            Connection::from_socket(UnixStream::connect(wayland)?).map_err(io::Error::other)?;
        let (globals, queue) = registry_queue_init(&conn).map_err(io::Error::other)?;
        let qh = queue.handle();
        let compositor = globals.bind(&qh, 1..=4, ()).map_err(io::Error::other)?;
        let layer_shell = LayerShell::bind(&globals, &qh).map_err(io::Error::other)?;
        let shm = Shm::from(
            globals
                .bind::<wl_shm::WlShm, _, _>(&qh, 1..=1, ())
                .map_err(io::Error::other)?,
        );
        let stride = geometry.width() * 4;
        let mut pool =
            RawPool::new((stride * geometry.height) as usize, &shm).map_err(io::Error::other)?;
        geometry.paint(pool.mmap());
        let buffer = pool.create_buffer(
            0,
            geometry.width(),
            geometry.height,
            stride,
            wl_shm::Format::Argb8888,
            (),
            &qh,
        );
        // The buffer keeps the server's backing memory alive after the pool is destroyed.
        drop(pool);

        let (wake, source) = make_ping()?;
        let visible = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let client = Client {
            registry: RegistryState::new(&globals),
            seat_state: SeatState::new(&globals, &qh),
            compositor,
            layer_shell,
            surface: Surface::Hidden,
            buffer,
            geometry,
            devices: HashMap::new(),
            visible: visible.clone(),
            emit: Box::new(emit),
        };
        let worker = thread::Builder::new()
            .name("session-bar".into())
            .spawn(move || {
                if let Err(err) = run(conn, queue, client, source, &worker_stop) {
                    eprintln!("armada-view: session bar: {err}");
                }
            })?;
        Ok(Self {
            height,
            visible,
            stop,
            wake,
            worker: Some(worker),
        })
    }

    pub(super) fn height(&self) -> u32 {
        self.height
    }

    pub(super) fn set_visible(&self, visible: bool) {
        if self.visible.swap(visible, Ordering::AcqRel) != visible {
            self.wake.ping();
        }
    }
}

impl Drop for Bar {
    fn drop(&mut self) {
        self.visible.store(false, Ordering::Release);
        self.stop.store(true, Ordering::Release);
        self.wake.ping();
        if let Some(worker) = self.worker.take() {
            if worker.join().is_err() {
                eprintln!("armada-view: session bar thread panicked");
            }
        }
    }
}

fn run(
    conn: Connection,
    queue: EventQueue<Client>,
    mut client: Client,
    wake: PingSource,
    stop: &AtomicBool,
) -> io::Result<()> {
    let qh = queue.handle();
    let mut events = EventLoop::try_new()?;
    WaylandSource::new(conn, queue)
        .insert(events.handle())
        .map_err(|err| err.error)?;
    events
        .handle()
        .insert_source(wake, |(), _, _| ())
        .map_err(|err| err.error)?;
    while !stop.load(Ordering::Acquire) {
        client.reconcile(&qh)?;
        events.dispatch(None, &mut client)?;
    }
    Ok(())
}

pub(super) const TARGET_WIDTH: f32 = 160.0;
pub(super) const HEIGHT: f32 = 104.0;
pub(super) const ICON_SIZE: f32 = 48.0;

struct Geometry {
    target_width: i32,
    height: i32,
}

type Point = (f64, f64);

impl Geometry {
    fn for_panel((width, height): (u32, u32)) -> io::Result<Self> {
        if width < 2 || height < 2 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid session bar panel width",
            ));
        }
        let scale = f64::from(crate::navigation::scale(iced::Size::new(
            width as f32,
            height as f32,
        )));
        Ok(Self {
            target_width: (f64::from(TARGET_WIDTH) * scale).round().max(1.0) as i32,
            height: (f64::from(HEIGHT) * scale).round().max(1.0) as i32,
        })
    }

    fn width(&self) -> i32 {
        2 * self.target_width
    }

    fn target(&self, (x, y): Point) -> Option<Action> {
        if !(0.0..f64::from(self.width())).contains(&x)
            || !(0.0..f64::from(self.height)).contains(&y)
        {
            return None;
        }
        Some(if x < f64::from(self.target_width) {
            Action::Overview
        } else {
            Action::Home
        })
    }

    fn paint(&self, canvas: &mut [u8]) {
        use crate::icons::Icon;
        use resvg::{tiny_skia, usvg};

        // Grayscale makes the premultiplied RGBA pixels valid Wayland ARGB8888.
        let mut bar =
            tiny_skia::PixmapMut::from_bytes(canvas, self.width() as u32, self.height as u32)
                .unwrap();
        bar.fill(tiny_skia::Color::from_rgba8(18, 18, 18, 102));
        let side = self.target_width as f32 * ICON_SIZE / TARGET_WIDTH;
        for (index, icon) in [Icon::Overview, Icon::Home].into_iter().enumerate() {
            let svg = icon.svg(crate::style::INK);
            let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).unwrap();
            let x = (index as f32 + 0.5) * self.target_width as f32 - side / 2.0;
            let y = (self.height as f32 - side) / 2.0;
            let transform = tiny_skia::Transform::from_scale(
                side / tree.size().width(),
                side / tree.size().height(),
            )
            .post_translate(x, y);
            resvg::render(&tree, transform, &mut bar);
        }
    }
}

struct Client {
    registry: RegistryState,
    seat_state: SeatState,
    compositor: WlCompositor,
    layer_shell: LayerShell,
    surface: Surface,
    buffer: WlBuffer,
    geometry: Geometry,
    devices: HashMap<WlSeat, Devices>,
    visible: Arc<AtomicBool>,
    emit: Box<dyn Fn(Action) + Send>,
}

enum Surface {
    Hidden,
    Configuring(LayerSurface),
    Mapped(LayerSurface),
    Closed,
}

impl Client {
    fn reconcile(&mut self, qh: &QueueHandle<Self>) -> io::Result<()> {
        match (&self.surface, self.visible.load(Ordering::Acquire)) {
            (Surface::Closed, _) => return Err(io::Error::other("compositor closed the overlay")),
            (Surface::Hidden, true) => {
                let surface = self.compositor.create_surface(qh, ());
                let region = self.compositor.create_region(qh, ());
                region.add(0, 0, self.geometry.width(), self.geometry.height);
                surface.set_input_region(Some(&region));
                region.destroy();
                let layer = self.layer_shell.create_layer_surface(
                    qh,
                    surface,
                    Layer::Overlay,
                    Some("armada-session-bar"),
                    None,
                );
                layer.set_anchor(Anchor::BOTTOM | Anchor::RIGHT);
                layer.set_size(self.geometry.width() as u32, self.geometry.height as u32);
                layer.set_exclusive_zone(self.geometry.height);
                layer.set_keyboard_interactivity(KeyboardInteractivity::None);
                layer.commit();
                self.surface = Surface::Configuring(layer);
            }
            (Surface::Configuring(_) | Surface::Mapped(_), false) => {
                self.surface = Surface::Hidden;
                for devices in self.devices.values_mut() {
                    devices.press = None;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn owns(&self, surface: &WlSurface) -> bool {
        matches!(&self.surface, Surface::Mapped(layer) if layer.wl_surface() == surface)
    }

    fn activate(&self, action: Option<Action>) {
        if let Some(action) = action.filter(|_| self.visible.load(Ordering::Acquire)) {
            (self.emit)(action);
        }
    }

    fn touch_devices(&mut self, touch: &WlTouch) -> Option<&mut Devices> {
        let devices = self.devices.get_mut(touch.data::<TouchData>()?.seat())?;
        (devices.touch.as_ref() == Some(touch)).then_some(devices)
    }
}

impl LayerShellHandler for Client {
    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        _: LayerSurfaceConfigure,
        _: u32,
    ) {
        if matches!(&self.surface, Surface::Configuring(pending) if pending == layer) {
            // Use the requested corner size. The immutable buffer can be attached again after hide.
            layer.wl_surface().attach(Some(&self.buffer), 0, 0);
            layer
                .wl_surface()
                .damage(0, 0, self.geometry.width(), self.geometry.height);
            layer.commit();
            self.surface = Surface::Mapped(layer.clone());
        }
    }

    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        if matches!(&self.surface, Surface::Configuring(current) | Surface::Mapped(current) if current == layer)
        {
            self.surface = Surface::Closed;
        }
    }
}

#[derive(Default)]
struct Devices {
    pointer: Option<WlPointer>,
    touch: Option<WlTouch>,
    press: Option<Press>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Contact {
    Pointer,
    Touch(i32),
}

struct Press {
    contact: Contact,
    started: Action,
    current: Option<Action>,
}

impl Devices {
    fn press(&mut self, contact: Contact, target: Option<Action>) {
        if self.press.is_none() {
            self.press = target.map(|started| Press {
                contact,
                started,
                current: target,
            });
        }
    }

    fn motion(&mut self, contact: Contact, target: Option<Action>) {
        if let Some(press) = self.press.as_mut().filter(|press| press.contact == contact) {
            press.current = target;
        }
    }

    fn release(&mut self, contact: Contact) -> Option<Action> {
        let press = self.press.take_if(|press| press.contact == contact)?;
        (press.current == Some(press.started)).then_some(press.started)
    }

    fn remove(&mut self, capability: Capability) {
        match capability {
            Capability::Pointer => {
                if let Some(pointer) = self.pointer.take().filter(|pointer| pointer.version() >= 3)
                {
                    pointer.release();
                }
                self.press
                    .take_if(|press| press.contact == Contact::Pointer);
            }
            Capability::Touch => {
                if let Some(touch) = self.touch.take().filter(|touch| touch.version() >= 3) {
                    touch.release();
                }
                self.press
                    .take_if(|press| matches!(press.contact, Contact::Touch(_)));
            }
            _ => {}
        }
    }
}

impl SeatHandler for Client {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}

    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: WlSeat,
        capability: Capability,
    ) {
        let devices = self.devices.entry(seat.clone()).or_default();
        let result = match capability {
            Capability::Pointer => self
                .seat_state
                .get_pointer(qh, &seat)
                .map(|pointer| devices.pointer = Some(pointer)),
            Capability::Touch => self
                .seat_state
                .get_touch(qh, &seat)
                .map(|touch| devices.touch = Some(touch)),
            _ => return,
        };
        if let Err(err) = result {
            eprintln!("armada-view: binding session bar input: {err}");
        }
    }

    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        seat: WlSeat,
        capability: Capability,
    ) {
        if let Some(devices) = self.devices.get_mut(&seat) {
            devices.remove(capability);
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, seat: WlSeat) {
        if let Some(mut devices) = self.devices.remove(&seat) {
            devices.remove(Capability::Pointer);
            devices.remove(Capability::Touch);
        }
    }
}

impl PointerHandler for Client {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        pointer: &WlPointer,
        events: &[PointerEvent],
    ) {
        const BTN_LEFT: u32 = 0x110;
        let Some(data) = pointer.data::<PointerData>() else {
            return;
        };
        for event in events {
            if !self.owns(&event.surface) {
                continue;
            }
            let target = self.geometry.target(event.position);
            let Some(devices) = self.devices.get_mut(data.seat()) else {
                return;
            };
            if devices.pointer.as_ref() != Some(pointer) {
                return;
            }
            match event.kind {
                PointerEventKind::Press {
                    button: BTN_LEFT, ..
                } => devices.press(Contact::Pointer, target),
                PointerEventKind::Release {
                    button: BTN_LEFT, ..
                } => {
                    devices.motion(Contact::Pointer, target);
                    let action = devices.release(Contact::Pointer);
                    self.activate(action);
                }
                PointerEventKind::Leave { .. } => {
                    devices
                        .press
                        .take_if(|press| press.contact == Contact::Pointer);
                }
                _ => {}
            }
        }
    }
}

impl TouchHandler for Client {
    fn down(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        touch: &WlTouch,
        _: u32,
        _: u32,
        surface: WlSurface,
        id: i32,
        position: Point,
    ) {
        if self.owns(&surface) {
            let target = self.geometry.target(position);
            if let Some(devices) = self.touch_devices(touch) {
                devices.press(Contact::Touch(id), target);
            }
        }
    }

    fn motion(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        touch: &WlTouch,
        _: u32,
        id: i32,
        position: Point,
    ) {
        let target = self.geometry.target(position);
        if let Some(devices) = self.touch_devices(touch) {
            devices.motion(Contact::Touch(id), target);
        }
    }

    fn up(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        touch: &WlTouch,
        _: u32,
        _: u32,
        id: i32,
    ) {
        let action = self
            .touch_devices(touch)
            .and_then(|devices| devices.release(Contact::Touch(id)));
        self.activate(action);
    }

    fn cancel(&mut self, _: &Connection, _: &QueueHandle<Self>, touch: &WlTouch) {
        if let Some(devices) = self.touch_devices(touch) {
            devices
                .press
                .take_if(|press| matches!(press.contact, Contact::Touch(_)));
        }
    }

    fn shape(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlTouch,
        _: i32,
        _: f64,
        _: f64,
    ) {
    }
    fn orientation(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlTouch, _: i32, _: f64) {}
}

impl ProvidesRegistryState for Client {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }

    registry_handlers![SeatState];
}

delegate_registry!(Client);
delegate_layer!(Client);
delegate_seat!(Client);
delegate_pointer!(Client);
delegate_touch!(Client);
delegate_noop!(Client: WlCompositor);
delegate_noop!(Client: WlRegion);
delegate_noop!(Client: ignore WlSurface);
delegate_noop!(Client: ignore WlBuffer);
delegate_noop!(Client: ignore wl_shm::WlShm);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overview_has_three_bars_and_home_has_a_hollow_square() {
        for panel in [(1240, 1080), (1280, 960), (1024, 768), (960, 720)] {
            let geometry = Geometry::for_panel(panel).unwrap();
            let mut pixels = vec![0; (geometry.width() * geometry.height * 4) as usize];
            geometry.paint(&mut pixels);
            for (x, strokes) in [
                (geometry.target_width / 2, 3),
                (geometry.target_width * 3 / 2, 2),
            ] {
                let column: Vec<_> = pixels
                    .chunks_exact(geometry.width() as usize * 4)
                    .map(|row| row[x as usize * 4] > 128)
                    .collect();
                assert_eq!(
                    column.windows(2).filter(|pair| !pair[0] && pair[1]).count(),
                    strokes,
                    "{panel:?}"
                );
            }
        }
    }

    #[test]
    fn corner_hit_targets_exclude_the_rest_of_the_app() {
        let geometry = Geometry::for_panel((1240, 1080)).unwrap();
        assert_eq!(geometry.target((0.0, 0.0)), Some(Action::Overview));
        assert_eq!(geometry.target((159.99, 103.99)), Some(Action::Overview));
        assert_eq!(geometry.target((160.0, 0.0)), Some(Action::Home));
        assert_eq!(geometry.target((319.99, 103.99)), Some(Action::Home));
        for outside in [(-0.1, 52.0), (320.0, 52.0), (80.0, -0.1), (80.0, 104.0)] {
            assert_eq!(geometry.target(outside), None);
        }
    }

    #[test]
    fn only_the_original_contact_can_release_inside_its_target() {
        let geometry = Geometry::for_panel((1240, 1080)).unwrap();
        let mut devices = Devices::default();
        let touch = Contact::Touch(1);
        let home = geometry.target((240.0, 52.0));
        let overview = geometry.target((80.0, 52.0));
        devices.press(touch, home);
        devices.press(Contact::Touch(2), overview);
        assert_eq!(devices.release(Contact::Touch(2)), None);
        assert_eq!(devices.release(touch), Some(Action::Home));
        assert_eq!(devices.release(touch), None);

        devices.press(touch, home);
        devices.motion(touch, overview);
        assert_eq!(devices.release(touch), None);

        devices.press(Contact::Pointer, overview);
        devices.motion(Contact::Pointer, geometry.target((320.0, 52.0)));
        assert_eq!(devices.release(Contact::Pointer), None);
    }
}
