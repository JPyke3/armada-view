use crate::{field_style, secondary_ink, Message};
use freedesktop_desktop_entry::{desktop_entries, get_languages_from_env, DesktopEntry};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, image, scrollable, svg, text, Column, Row, Space};
use iced::{border, Color, ContentFit, Element, Fill, Font};
use std::collections::HashSet;
use std::env;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const MAX_COLUMNS: usize = 6;
const TILE_MIN_WIDTH: f32 = 160.0;
const GRID_GAP: u16 = 14;
const TILE_HEIGHT: u16 = 129;
const ICON_SIZE: u16 = 64;

#[derive(Debug, Clone)]
pub(super) struct AppTile {
    name: String,
    icon: Option<AppIcon>,
}

#[derive(Debug, Clone)]
enum AppIcon {
    Vector(svg::Handle),
    Raster(image::Handle),
}

pub(super) fn installed() -> Vec<AppTile> {
    let locales = get_languages_from_env();
    let theme = plasma_icon_theme();
    let fallback = themed_icon("application-x-executable", &theme);
    let mut seen = HashSet::new();
    let mut apps: Vec<_> = desktop_entries(&locales)
        .into_iter()
        .filter(|entry| seen.insert(entry.id().to_owned()) && shown_in_plasma(entry))
        .filter_map(|entry| {
            let name = entry.name(&locales)?.into_owned();
            let icon = entry
                .icon()
                .and_then(|name| {
                    let path = Path::new(name);
                    if path.is_absolute() {
                        path.is_file().then(|| path.to_owned())
                    } else {
                        themed_icon(name, &theme)
                    }
                })
                .or_else(|| fallback.clone())
                .map(|path| {
                    if path.extension().is_some_and(|ext| ext == "svg") {
                        AppIcon::Vector(svg::Handle::from_path(path))
                    } else {
                        AppIcon::Raster(image::Handle::from_path(path))
                    }
                });
            Some(AppTile { name, icon })
        })
        .collect();
    apps.sort_by_cached_key(|app| app.name.to_lowercase());
    apps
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

pub(super) fn view(apps: Option<&[AppTile]>, window_width: f32) -> Element<'_, Message> {
    let columns = (((window_width - 96.0) / (TILE_MIN_WIDTH + f32::from(GRID_GAP))) as usize)
        .clamp(1, MAX_COLUMNS);
    let status = match apps.map(<[_]>::len) {
        None => "Loading installed apps…".to_owned(),
        Some(1) => "1 installed app".to_owned(),
        Some(count) => format!("{count} installed apps"),
    };
    let header = column![
        text("Apps").size(54).font(Font {
            weight: iced::font::Weight::Bold,
            ..Font::DEFAULT
        }),
        text(status).size(20).color(secondary_ink()),
    ]
    .spacing(3);

    let content: Element<_> = if let Some([]) = apps {
        container(text("No apps found").size(28).color(secondary_ink()))
            .center(Fill)
            .into()
    } else {
        let grid = Column::with_children(apps.unwrap_or_default().chunks(columns).map(|apps| {
            Row::with_children(apps.iter().map(tile))
                .extend((apps.len()..columns).map(|_| Space::new(Fill, TILE_HEIGHT).into()))
                .spacing(GRID_GAP)
                .width(Fill)
                .into()
        }))
        .spacing(GRID_GAP)
        .padding([0, 12]);
        scrollable(grid)
            .width(Fill)
            .height(Fill)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(6).scroller_width(6),
            ))
            .style(|theme, status| {
                let mut style = scrollable::default(theme, status);
                style.vertical_rail.background = Some(Color::from_rgb8(0x1d, 0x27, 0x33).into());
                if status == scrollable::Status::Active {
                    style.vertical_rail.scroller.color = Color::from_rgb8(0x60, 0x71, 0x84);
                }
                style
            })
            .into()
    };

    container(column![container(header).padding([0, 12]), content].spacing(28))
        .width(Fill)
        .height(Fill)
        .padding(iced::Padding {
            top: 38.0,
            bottom: crate::navigation::MENU_HEIGHT_INSET,
            left: 36.0,
            right: 36.0,
        })
        .style(field_style)
        .into()
}

fn tile(app: &AppTile) -> Element<'_, Message> {
    let icon: Element<_> = match &app.icon {
        Some(AppIcon::Vector(handle)) => svg(handle.clone())
            .width(ICON_SIZE)
            .height(ICON_SIZE)
            .into(),
        Some(AppIcon::Raster(handle)) => image(handle.clone())
            .content_fit(ContentFit::Contain)
            .width(ICON_SIZE)
            .height(ICON_SIZE)
            .into(),
        None => Space::new(ICON_SIZE, ICON_SIZE).into(),
    };
    let label = text(&app.name)
        .size(17)
        .line_height(iced::widget::text::LineHeight::Absolute(19.0.into()))
        .width(Fill)
        .height(38)
        .align_x(Horizontal::Center)
        .align_y(Vertical::Center)
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph);
    container(
        column![icon, container(label).clip(true)]
            .spacing(8)
            .align_x(Horizontal::Center),
    )
    .center_x(Fill)
    .center_y(TILE_HEIGHT)
    .padding([8, 8])
    .style(|_| container::Style {
        background: Some(Color::from_rgb8(0x17, 0x20, 0x2b).into()),
        border: border::rounded(16)
            .width(1)
            .color(Color::from_rgb8(0x25, 0x30, 0x3d)),
        ..container::Style::default()
    })
    .into()
}
