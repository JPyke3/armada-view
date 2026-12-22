pub(super) mod launch;
mod touch;

use crate::scroll;
use crate::style::{ACCENT, INK, MUTED, OUTLINE, PANEL, SEMIBOLD};
use crate::Message;
use freedesktop_desktop_entry::{default_paths, DesktopEntry, Iter};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{
    button, column, container, image, row, scrollable, stack, svg, text, Column, Row, Space,
};
use iced::{border, Background, Color, ContentFit, Element, Fill, Task};
use std::cell::Cell;
use std::collections::HashSet;
use std::env;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;

const GRID: &str = "apps-grid";
const COLUMNS: usize = 4;
const ICON_SIZE: u16 = 88;
const TILE_HEIGHT: u16 = 160;
const CATEGORY_WIDTH: u16 = 376;

#[derive(Debug, Clone)]
pub(super) enum Action {
    Loaded(Vec<AppTile>),
    ChooseCategory,
    Filter(Category),
    Launch(String),
    LaunchStatus(String, Result<(), launch::Failure>),
    Retry,
    Dismiss,
}

#[derive(Default)]
enum Sheet {
    #[default]
    Browse,
    Categories,
    Opening(String),
    Failed {
        id: String,
        reason: launch::Failure,
    },
}

pub(super) struct Apps {
    catalog: Option<Vec<AppTile>>,
    category: Category,
    sheet: Sheet,
    scroll_position: Rc<Cell<f32>>,
}

impl Default for Apps {
    fn default() -> Self {
        Self {
            catalog: None,
            category: Category::All,
            sheet: Sheet::Browse,
            scroll_position: Rc::default(),
        }
    }
}

impl Apps {
    pub(super) fn load() -> Task<Message> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(installed)
                    .await
                    .unwrap_or_default()
            },
            |apps| Message::Apps(Action::Loaded(apps)),
        )
    }

    pub(super) fn launch_in_progress(&self) -> bool {
        matches!(self.sheet, Sheet::Opening(_))
    }

    pub(super) fn dismiss_dialog(&mut self) -> bool {
        if matches!(self.sheet, Sheet::Categories | Sheet::Failed { .. }) {
            self.sheet = Sheet::Browse;
            true
        } else {
            false
        }
    }

    pub(super) fn update(
        &mut self,
        action: Action,
        start: impl FnOnce(String) -> Result<(), launch::Failure>,
    ) -> Task<Message> {
        match action {
            Action::Loaded(apps) => self.catalog = Some(apps),
            Action::ChooseCategory if matches!(self.sheet, Sheet::Browse) => {
                self.sheet = Sheet::Categories;
            }
            Action::Filter(category) if matches!(self.sheet, Sheet::Categories) => {
                self.sheet = Sheet::Browse;
                if self.category != category {
                    self.category = category;
                    self.scroll_position.set(0.0);
                    return scrollable::snap_to(
                        scrollable::Id::new(GRID),
                        scrollable::RelativeOffset::START,
                    );
                }
            }
            Action::Launch(id) if matches!(self.sheet, Sheet::Browse) => self.open(id, start),
            Action::LaunchStatus(id, result) if matches!(&self.sheet, Sheet::Opening(opening) if *opening == id) =>
            {
                self.sheet = match result {
                    Ok(()) => Sheet::Browse,
                    Err(reason) => Sheet::Failed { id, reason },
                };
            }
            Action::Retry => {
                if let Sheet::Failed { id, .. } = &self.sheet {
                    self.open(id.clone(), start);
                }
            }
            Action::Dismiss => {
                self.dismiss_dialog();
            }
            _ => {}
        }
        Task::none()
    }

    fn open(&mut self, id: String, start: impl FnOnce(String) -> Result<(), launch::Failure>) {
        if self.app(&id).is_some() {
            self.sheet = match start(id.clone()) {
                Ok(()) => Sheet::Opening(id),
                Err(reason) => Sheet::Failed { id, reason },
            };
        }
    }

    pub(super) fn session_card<'a>(
        &'a self,
        window: &'a crate::session::App,
    ) -> crate::session_ui::Card<'a> {
        let app = self.app(&window.desktop_id);
        crate::session_ui::Card {
            id: window.id,
            label: app.map_or(window.label.as_str(), |app| app.name.as_str()),
            icon: catalog_icon(app.and_then(|app| app.icon.as_ref())),
            preview: window.preview.clone(),
        }
    }

    pub(super) fn view(&self, width: f32) -> Element<'_, Message> {
        let apps = self.catalog.as_deref().unwrap_or_default();
        let shown: Vec<_> = apps
            .iter()
            .filter(|app| self.category.includes(app))
            .collect();
        let mut header = row![text("Apps").size(52).font(SEMIBOLD).color(INK)]
            .align_y(Vertical::Center)
            .spacing(32)
            .width(Fill)
            .height(96);
        if !apps.is_empty() {
            header = header.push(text(app_count(shown.len())).size(28).color(MUTED));
            header = header.push(Space::with_width(Fill));
            header = header.push(
                panel_button(
                    row![
                        text(self.category.label()).size(32),
                        Space::with_width(Fill),
                        symbol(CHEVRON, INK, 34),
                    ]
                    .height(Fill)
                    .align_y(Vertical::Center),
                    Action::ChooseCategory,
                )
                .width(CATEGORY_WIDTH.min((width * 0.46) as u16))
                .height(96)
                .padding([0, 30]),
            );
        }

        let body: Element<_> = match self.catalog {
            None => container(text("Loading installed apps…").size(32).color(MUTED))
                .center(Fill)
                .into(),
            Some(_) if apps.is_empty() => column![Space::with_height(50), empty_catalog()].into(),
            Some(_) => grid(&shown, self.scroll_position.clone()),
        };
        let browse = column![header, body].spacing(16).width(Fill).height(Fill);
        let dialog = match &self.sheet {
            Sheet::Browse => None,
            Sheet::Categories => Some(self.categories(apps)),
            Sheet::Opening(id) => Some(launch_dialog(self.app(id), None)),
            Sheet::Failed { id, reason } => Some(launch_dialog(self.app(id), Some(*reason))),
        };
        let mut layers = stack![browse].width(Fill).height(Fill);
        if let Some(dialog) = dialog {
            layers = layers.push(touch::modal(
                container(dialog)
                    .width(Fill)
                    .height(Fill)
                    .align_x(if matches!(self.sheet, Sheet::Categories) {
                        Horizontal::Right
                    } else {
                        Horizontal::Center
                    })
                    .align_y(if matches!(self.sheet, Sheet::Categories) {
                        Vertical::Top
                    } else {
                        Vertical::Center
                    })
                    .style(|_| {
                        container::Style::from(Color {
                            a: 0.62,
                            ..Color::BLACK
                        })
                    })
                    .into(),
            ));
        }
        layers.into()
    }

    fn categories<'a>(&self, apps: &'a [AppTile]) -> Element<'a, Message> {
        let mut rows = Column::new().spacing(4).width(Fill);
        for category in Category::ALL {
            let count = apps.iter().filter(|app| category.includes(app)).count();
            if count == 0 {
                continue;
            }
            let selected = category == self.category;
            rows = rows.push(
                button(
                    row![
                        text(category.label()).size(36).font(if selected {
                            SEMIBOLD
                        } else {
                            iced::Font::DEFAULT
                        }),
                        Space::with_width(Fill),
                        text(count).size(32).color(MUTED),
                    ]
                    .height(Fill)
                    .align_y(Vertical::Center),
                )
                .height(96)
                .width(Fill)
                .padding([0, 24])
                .on_press(Message::Apps(Action::Filter(category)))
                .style(move |_, status| button_ink(status, selected.then_some(OUTLINE), 20.0)),
            );
        }
        let title = row![
            text("Choose a category").size(44).font(SEMIBOLD).color(INK),
            Space::with_width(Fill),
            button(container(symbol(CLOSE, MUTED, 38)).center(Fill))
                .width(80)
                .height(80)
                .padding(0)
                .on_press(Message::Apps(Action::Dismiss))
                .style(|_, status| button_ink(status, None, 20.0)),
        ]
        .align_y(Vertical::Center)
        .spacing(12)
        .padding([0, 20]);
        container(
            column![title, scroll::vertical(rows.into()).width(Fill)]
                .spacing(14)
                .padding(24),
        )
        .width(696)
        .max_height(744)
        .clip(true)
        .style(|_| panel_style(40.0))
        .into()
    }

    fn app(&self, id: &str) -> Option<&AppTile> {
        self.catalog
            .as_deref()
            .unwrap_or_default()
            .iter()
            .find(|app| app.id == id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Category {
    All,
    Menu {
        key: &'static str,
        label: &'static str,
    },
    Other,
}

impl Category {
    const ALL: [Self; 13] = [
        Self::All,
        Self::Menu {
            key: "Development",
            label: "Development",
        },
        Self::Menu {
            key: "Education",
            label: "Education",
        },
        Self::Menu {
            key: "Game",
            label: "Games",
        },
        Self::Menu {
            key: "Graphics",
            label: "Graphics",
        },
        Self::Menu {
            key: "Network",
            label: "Internet",
        },
        Self::Menu {
            key: "AudioVideo",
            label: "Multimedia",
        },
        Self::Menu {
            key: "Office",
            label: "Office",
        },
        Self::Menu {
            key: "Science",
            label: "Science",
        },
        Self::Menu {
            key: "Settings",
            label: "Settings",
        },
        Self::Menu {
            key: "System",
            label: "System",
        },
        Self::Menu {
            key: "Utility",
            label: "Utilities",
        },
        Self::Other,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::All => "All categories",
            Self::Menu { label, .. } => label,
            Self::Other => "Other",
        }
    }

    fn includes(self, app: &AppTile) -> bool {
        self == Self::All || app.categories.contains(&self)
    }

    fn from_entry(entry: &DesktopEntry) -> Vec<Self> {
        let keys = entry.categories().unwrap_or_default();
        let mut categories: Vec<_> = Self::ALL
            .into_iter()
            .filter(|category| matches!(category, Self::Menu { key, .. } if keys.contains(key)))
            .collect();
        if categories.is_empty() {
            categories.push(Self::Other);
        }
        categories
    }
}

#[derive(Debug, Clone)]
pub(super) struct AppTile {
    id: String,
    name: String,
    icon: Option<image::Handle>,
    categories: Vec<Category>,
}

fn app_icon(path: PathBuf) -> Option<image::Handle> {
    if path.extension().is_some_and(|ext| ext == "svg") {
        svg_icon(&std::fs::read(path).ok()?)
    } else {
        Some(image::Handle::from_path(path))
    }
}

fn svg_icon(bytes: &[u8]) -> Option<image::Handle> {
    use resvg::{tiny_skia, usvg};

    let tree = usvg::Tree::from_data(bytes, &usvg::Options::default()).ok()?;
    let size = tree.size();
    let side = f32::from(ICON_SIZE);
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

fn installed() -> Vec<AppTile> {
    if inside_flatpak() {
        return Vec::new();
    }
    let locales = locales();
    let theme = plasma_icon_theme();
    let fallback = themed_icon("application-x-executable", &theme);
    let mut seen = HashSet::new();
    let mut apps: Vec<_> = entries(&locales)
        .filter(|entry| seen.insert(entry.id().to_owned()) && shown_in_plasma(entry))
        .filter_map(|entry| {
            launch::launch_args(&entry, &locales)?;
            let name = entry.name(&locales)?.into_owned();
            let icon = entry
                .icon()
                .and_then(|name| {
                    let path = Path::new(name);
                    if path.is_absolute() {
                        path.is_file().then(|| path.to_owned())
                    } else {
                        themed_icon(name, &theme).or_else(|| flatpak_icon(&entry.path, name))
                    }
                })
                .or_else(|| fallback.clone())
                .and_then(app_icon);
            Some(AppTile {
                id: entry.id().to_owned(),
                name,
                icon,
                categories: Category::from_entry(&entry),
            })
        })
        .collect();
    apps.sort_by_cached_key(|app| app.name.to_lowercase());
    apps
}

fn inside_flatpak() -> bool {
    Path::new("/.flatpak-info").is_file()
}

fn entries(locales: &[String]) -> impl Iterator<Item = DesktopEntry> + '_ {
    let flatpak_user =
        env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share/flatpak"));
    let flatpak_system = env::var_os("FLATPAK_SYSTEM_DIR")
        .map_or_else(|| PathBuf::from("/var/lib/flatpak"), PathBuf::from);
    Iter::new(
        default_paths().chain(
            flatpak_user
                .into_iter()
                .chain([flatpak_system])
                .map(|root| root.join("exports/share/applications")),
        ),
    )
    .entries(Some(locales))
}

fn locales() -> Vec<String> {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(|key| env::var(key).ok())
        .find(|value| !value.is_empty());
    let language = env::var("LANGUAGE").unwrap_or_default();
    language
        .split(':')
        .filter(|value| !value.is_empty())
        .chain(locale.as_deref())
        .map(|value| {
            let (base, modifier) = value.split_once('@').unwrap_or((value, ""));
            let base = base.split_once('.').map_or(base, |(base, _)| base);
            if modifier.is_empty() {
                base.to_owned()
            } else {
                format!("{base}@{modifier}")
            }
        })
        .collect()
}

fn shown_in_plasma(entry: &DesktopEntry) -> bool {
    entry.type_() == Some("Application")
        && !entry.hidden()
        && !entry.no_display()
        && entry
            .only_show_in()
            .is_none_or(|desktops| desktops.contains(&"KDE"))
        && entry
            .not_show_in()
            .is_none_or(|desktops| !desktops.contains(&"KDE"))
        && entry.try_exec().is_none_or(executable_on_path)
}

fn executable_on_path(value: &str) -> bool {
    fn executable(path: &Path) -> bool {
        path.metadata()
            .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
    }
    let path = Path::new(value);
    if path.is_absolute() {
        executable(path)
    } else {
        env::var_os("PATH")
            .is_some_and(|dirs| env::split_paths(&dirs).any(|dir| executable(&dir.join(path))))
    }
}

fn plasma_icon_theme() -> String {
    Command::new("kreadconfig6")
        .args([
            "--file",
            "kdeglobals",
            "--group",
            "Icons",
            "--key",
            "Theme",
            "--default",
            "breeze",
        ])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|theme| theme.trim().to_owned())
        .filter(|theme| !theme.is_empty())
        .unwrap_or_else(|| "breeze".to_owned())
}

fn themed_icon(name: &str, theme: &str) -> Option<PathBuf> {
    freedesktop_icons::lookup(name)
        .with_theme(theme)
        .with_size(ICON_SIZE)
        .find()
}

fn flatpak_icon(entry_path: &Path, name: &str) -> Option<PathBuf> {
    let share = entry_path.parent()?.parent()?;
    if !share.ends_with("exports/share") || Path::new(name).file_name()? != name {
        return None;
    }
    let hicolor = share.join("icons/hicolor");
    let scalable = hicolor.join("scalable/apps").join(format!("{name}.svg"));
    if scalable.is_file() {
        return Some(scalable);
    }
    let file = format!("{name}.png");
    hicolor
        .read_dir()
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|dir| {
            let name = dir.file_name();
            let (width, height) = name.to_str()?.split_once('x')?;
            let size: u16 = width.parse().ok()?;
            let path = dir.path().join("apps").join(&file);
            (width == height && path.is_file()).then_some((ICON_SIZE.abs_diff(size), path))
        })
        .min()
        .map(|(_, path)| path)
}

fn grid<'a>(apps: &[&'a AppTile], offset: Rc<Cell<f32>>) -> Element<'a, Message> {
    let rows = Column::with_children(apps.chunks(COLUMNS).map(|apps| {
        Row::with_children(apps.iter().copied().map(tile))
            .extend((apps.len()..COLUMNS).map(|_| Space::new(Fill, TILE_HEIGHT).into()))
            .spacing(24)
            .width(Fill)
            .into()
    }))
    .spacing(4)
    .width(Fill);
    scroll::vertical(rows.into())
        .remember_offset(offset)
        .id(scrollable::Id::new(GRID))
        .width(Fill)
        .height(Fill)
        .into()
}

fn catalog_icon(icon: Option<&image::Handle>) -> Element<'static, Message> {
    match icon {
        Some(handle) => image(handle.clone())
            .content_fit(ContentFit::Contain)
            .width(ICON_SIZE)
            .height(ICON_SIZE)
            .into(),
        None => symbol(APPLICATION, MUTED, ICON_SIZE),
    }
}

fn tile(app: &AppTile) -> Element<'_, Message> {
    let label = text(&app.name)
        .size(30)
        .line_height(iced::widget::text::LineHeight::Absolute(32.0.into()))
        .width(Fill)
        .height(64)
        .align_x(iced::Center)
        .align_y(Vertical::Top)
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph);
    button(
        column![catalog_icon(app.icon.as_ref()), container(label).clip(true)]
            .spacing(8)
            .align_x(iced::Center),
    )
    .width(Fill)
    .height(TILE_HEIGHT)
    .padding(0)
    .on_press(Message::Apps(Action::Launch(app.id.clone())))
    .style(|_, status| button_ink(status, None, 24.0))
    .into()
}

fn empty_catalog() -> Element<'static, Message> {
    let (title, detail) = if inside_flatpak() {
        (
            "Apps need the native build",
            "Use the version included with Armada or the AppImage to open apps on this screen.",
        )
    } else {
        (
            "No applications found",
            "Compatible apps from your Plasma menu appear here.",
        )
    };
    container(
        column![
            symbol(GRID_SYMBOL, MUTED, 60),
            text(title).size(54).font(SEMIBOLD).color(INK),
            text(detail).size(36).color(MUTED),
        ]
        .spacing(22),
    )
    .width(Fill)
    .height(436)
    .padding([46, 44])
    .style(|_| container::Style::from(PANEL).border(border::rounded(32)))
    .into()
}

fn launch_dialog(app: Option<&AppTile>, failure: Option<launch::Failure>) -> Element<'_, Message> {
    let (title, detail) = match failure {
        Some(reason) => ("COULD NOT OPEN ON BOTTOM SCREEN", reason.label()),
        None => (
            "OPENING ON BOTTOM SCREEN",
            "There is no main screen fallback.",
        ),
    };
    let name = app.map_or("Application", |app| app.name.as_str());
    let selected = row![
        catalog_icon(app.and_then(|app| app.icon.as_ref())),
        container(
            text(name)
                .size(58)
                .font(SEMIBOLD)
                .color(INK)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
        )
        .max_height(140)
        .clip(true),
    ]
    .align_y(Vertical::Center)
    .spacing(24);
    let mut content = column![
        text(title).size(25).font(SEMIBOLD).color(MUTED),
        selected,
        Space::with_height(12),
        text(detail).size(32).color(MUTED),
    ]
    .spacing(24);
    if failure.is_some() {
        content = content.push(
            row![
                panel_button(
                    container(text("Try again").size(32).color(ACCENT)).center_y(Fill),
                    Action::Retry,
                )
                .height(88),
                panel_button(
                    container(text("Back to Apps").size(32)).center_y(Fill),
                    Action::Dismiss,
                )
                .height(88),
            ]
            .spacing(18),
        );
    }
    container(content)
        .width(728)
        .padding([38, 46])
        .style(|_| panel_style(40.0))
        .into()
}

fn panel_button<'a>(
    content: impl Into<Element<'a, Message>>,
    action: Action,
) -> button::Button<'a, Message> {
    button(content)
        .padding([12, 24])
        .on_press(Message::Apps(action))
        .style(|_, status| button::Style {
            border: border::rounded(26).width(2).color(OUTLINE),
            ..button_ink(status, Some(PANEL), 26.0)
        })
}

fn panel_style(radius: f32) -> container::Style {
    container::Style::from(PANEL).border(border::rounded(radius).width(2).color(OUTLINE))
}

fn button_ink(status: button::Status, idle: Option<Color>, radius: f32) -> button::Style {
    let fill = match status {
        button::Status::Hovered => Some(Color { a: 0.60, ..OUTLINE }),
        button::Status::Pressed => Some(OUTLINE),
        _ => idle,
    };
    button::Style {
        background: fill.map(Background::Color),
        text_color: INK,
        border: border::rounded(radius),
        ..button::Style::default()
    }
}

fn app_count(count: usize) -> String {
    if count == 1 {
        "1 app".into()
    } else {
        format!("{count} apps")
    }
}

fn symbol(path: &str, ink: Color, size: u16) -> Element<'static, Message> {
    let [r, g, b, _] = ink.into_rgba8();
    let markup = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#{r:02x}{g:02x}{b:02x}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">{path}</svg>"##
    );
    svg(svg::Handle::from_memory(markup.into_bytes()))
        .width(size)
        .height(size)
        .into()
}

const CHEVRON: &str = r#"<path d="m5 9 7 7 7-7"/>"#;
const CLOSE: &str = r#"<path d="m6 6 12 12M18 6 6 18"/>"#;
const APPLICATION: &str =
    r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 9h18m-14-2h1"/>"#;
const GRID_SYMBOL: &str = r#"<path d="M2 2h8v8H2zm12 0h8v8h-8zM2 14h8v8H2zm12 0h8v8h-8z"/>"#;

#[test]
fn grid_icons_keep_aspect_ratio_and_translucent_edges() {
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="2"><rect width="4" height="2" fill="red" opacity=".5"/></svg>"#;
    let Some(image::Handle::Rgba {
        width,
        height,
        pixels,
        ..
    }) = svg_icon(svg)
    else {
        panic!("missing app icon");
    };
    assert_eq!(width, u32::from(ICON_SIZE));
    assert_eq!(height * 2, width);
    assert_eq!(&pixels[..4], &[255, 0, 0, 128]);
    assert!(svg_icon(b"invalid").is_none());
}
