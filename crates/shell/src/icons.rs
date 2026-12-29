use iced::widget::{image, Space};
use iced::{Color, ContentFit, Element};
use std::{cell::RefCell, collections::HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Armada,
    Sun,
    Moon,
    Display,
    Window,
    Gamepad,
    Aim,
    Gyro,
    Swipe,
    Lighting,
    Gauge,
    Sliders,
    Fan,
    Temperature,
    Cpu,
    Gpu,
    Layers,
    Folder,
    Terminal,
    Usb,
    Touch,
    Download,
    File,
    Copy,
    Reset,
    Trash,
    Radio(bool),
    GameProfiles,
    PowerProfiles,
    Power,
    Apps,
    Performance,
    Settings,
    Close,
    Back,
    Down,
    Left,
    Right,
    Home,
    Overview,
    Memory,
    Battery,
    BatteryLow,
    BatteryMedium,
    BatteryFull,
}

impl Icon {
    pub fn svg(self, ink: Color) -> String {
        let source = match self {
            Self::Armada => include_str!("../assets/armada-mark-white.svg"),
            Self::Sun => include_str!("../assets/lucide/sun.svg"),
            Self::Moon => include_str!("../assets/lucide/moon.svg"),
            Self::Display => include_str!("../assets/lucide/monitor.svg"),
            Self::Window => include_str!("../assets/lucide/app-window.svg"),
            Self::Gamepad => include_str!("../assets/lucide/gamepad-2.svg"),
            Self::Aim => include_str!("../assets/lucide/crosshair.svg"),
            Self::Gyro => include_str!("../assets/lucide/move-3d.svg"),
            Self::Swipe => include_str!("../assets/lucide/arrow-left-to-line.svg"),
            Self::Lighting => include_str!("../assets/lucide/sparkles.svg"),
            Self::Gauge => include_str!("../assets/lucide/gauge.svg"),
            Self::Sliders => include_str!("../assets/lucide/sliders-horizontal.svg"),
            Self::Fan => include_str!("../assets/lucide/fan.svg"),
            Self::Temperature => include_str!("../assets/lucide/thermometer.svg"),
            Self::Cpu => include_str!("../assets/lucide/cpu.svg"),
            Self::Gpu => include_str!("../assets/lucide/gpu.svg"),
            Self::Layers => include_str!("../assets/lucide/layers.svg"),
            Self::Folder => include_str!("../assets/lucide/folder.svg"),
            Self::Terminal => include_str!("../assets/lucide/terminal.svg"),
            Self::Usb => include_str!("../assets/lucide/usb.svg"),
            Self::Touch => include_str!("../assets/lucide/pointer.svg"),
            Self::Download => include_str!("../assets/lucide/download.svg"),
            Self::File => include_str!("../assets/lucide/file-text.svg"),
            Self::Copy => include_str!("../assets/lucide/copy.svg"),
            Self::Reset => include_str!("../assets/lucide/rotate-ccw.svg"),
            Self::Trash => include_str!("../assets/lucide/trash-2.svg"),
            Self::Radio(false) => include_str!("../assets/lucide/circle.svg"),
            Self::Radio(true) => include_str!("../assets/lucide/circle-check.svg"),
            Self::GameProfiles => include_str!("../assets/lucide/folder-cog.svg"),
            Self::PowerProfiles => include_str!("../assets/lucide/zap.svg"),
            Self::Power => include_str!("../assets/lucide/power.svg"),
            Self::Apps => include_str!("../assets/lucide/layout-grid.svg"),
            Self::Performance => include_str!("../assets/lucide/activity.svg"),
            Self::Settings => include_str!("../assets/lucide/settings.svg"),
            Self::Close => include_str!("../assets/lucide/x.svg"),
            Self::Back => include_str!("../assets/lucide/arrow-left.svg"),
            Self::Down => include_str!("../assets/lucide/chevron-down.svg"),
            Self::Left => include_str!("../assets/lucide/chevron-left.svg"),
            Self::Right => include_str!("../assets/lucide/chevron-right.svg"),
            Self::Home => include_str!("../assets/lucide/menu.svg"),
            Self::Overview => include_str!("../assets/lucide/square.svg"),
            Self::Memory => include_str!("../assets/lucide/memory-stick.svg"),
            Self::Battery => include_str!("../assets/lucide/battery.svg"),
            Self::BatteryLow => include_str!("../assets/lucide/battery-low.svg"),
            Self::BatteryMedium => include_str!("../assets/lucide/battery-medium.svg"),
            Self::BatteryFull => include_str!("../assets/lucide/battery-full.svg"),
        };
        let [r, g, b, _] = ink.into_rgba8();
        source.replace("currentColor", &format!("#{r:02x}{g:02x}{b:02x}"))
    }
}

type Key = (Icon, [u8; 4]);

// iced_tiny_skia 0.13 applies the viewport scale twice to SVGs. Remove once fixed upstream.
pub fn icon<'a, Message: 'a>(symbol: Icon, ink: Color, size: f32) -> Element<'a, Message> {
    let key = (symbol, ink.into_rgba8());
    thread_local! {
        static ICONS: RefCell<HashMap<Key, image::Handle>> = RefCell::default();
    }
    let handle = ICONS.with(|icons| {
        let mut icons = icons.borrow_mut();
        if let Some(handle) = icons.get(&key) {
            return Some(handle.clone());
        }
        let handle = rasterize(symbol.svg(ink).as_bytes(), 96.0)?;
        icons.insert(key, handle.clone());
        Some(handle)
    });
    match handle {
        Some(handle) => image(handle)
            .width(size)
            .height(size)
            .content_fit(ContentFit::Contain)
            .into(),
        None => Space::new(size, size).into(),
    }
}

pub fn rasterize(bytes: &[u8], side: f32) -> Option<image::Handle> {
    use resvg::{tiny_skia, usvg};

    let tree = usvg::Tree::from_data(bytes, &usvg::Options::default()).ok()?;
    let size = tree.size();
    let scale = side / size.width().max(size.height());
    let size = size
        .scale_to(tiny_skia::Size::from_wh(side, side)?)
        .to_int_size();
    let mut pixels = tiny_skia::Pixmap::new(size.width(), size.height())?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixels.as_mut(),
    );
    let rgba: Vec<u8> = pixels
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let p = pixel.demultiply();
            [p.red(), p.green(), p.blue(), p.alpha()]
        })
        .collect();
    Some(image::Handle::from_rgba(size.width(), size.height(), rgba))
}
