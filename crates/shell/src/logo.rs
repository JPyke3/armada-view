use ::image::imageops::FilterType;
use ::image::RgbaImage;
use iced::advanced::{layout, mouse, renderer, widget::Tree, Layout, Widget};
use iced::widget::{image, stack};
use iced::{ContentFit, Element, Fill, Point, Rectangle, Renderer, Size, Theme};
use std::fs::{self, Metadata};
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

pub fn find_hashed(app_cache: &Path, names: &[&str]) -> Option<(PathBuf, Metadata)> {
    fs::read_dir(app_cache)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| {
            let name = entry.file_name();
            let hash = name.as_encoded_bytes();
            hash.len() == 40 && hash.iter().all(u8::is_ascii_hexdigit)
        })
        .filter_map(|entry| {
            let folder = entry.path();
            names.iter().find_map(|name| {
                let path = folder.join(name);
                let metadata = path.metadata().ok()?;
                metadata.is_file().then_some((path, metadata))
            })
        })
        .max_by(|(a_path, a_meta), (b_path, b_meta)| {
            a_meta
                .modified()
                .ok()
                .cmp(&b_meta.modified().ok())
                .then_with(|| a_path.cmp(b_path))
        })
}

pub(super) struct Hero<'a> {
    pub handle: &'a image::Handle,
    pub visible: f32,
}

impl<Message> Widget<Message, Theme, Renderer> for Hero<'_> {
    fn size(&self) -> Size<iced::Length> {
        Size::new(Fill, Fill)
    }

    fn layout(&self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn draw(
        &self,
        _: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::image::Renderer as _;
        use iced::advanced::{image, Renderer as _};
        let bounds = layout.bounds();
        let Some(clip) = (Rectangle {
            height: self.visible,
            ..bounds
        })
        .intersection(viewport) else {
            return;
        };
        let pixels = renderer.measure_image(self.handle);
        let size = ContentFit::Cover.fit(
            Size::new(pixels.width as f32, pixels.height as f32),
            bounds.size(),
        );
        let origin = Point::new(
            bounds.center_x() - size.width / 2.0,
            bounds.center_y() - size.height / 2.0,
        );
        renderer.with_layer(clip, |renderer| {
            renderer.draw_image(
                image::Image::new(self.handle.clone()).snap(true),
                Rectangle::new(origin, size),
            );
            renderer.draw_image(image::Image::new(scrim().clone()).snap(true), bounds);
        });
    }
}

// The same vertical gradient covers every hero. Sample one cached column across the panel.
fn scrim() -> &'static image::Handle {
    static SCRIM: std::sync::OnceLock<image::Handle> = std::sync::OnceLock::new();
    SCRIM.get_or_init(|| {
        let [r, g, b, _] = crate::style::FIELD.into_rgba8();
        let ease = |t: f32| {
            let t = t.clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        const ROWS: u32 = 1024;
        let pixels: Vec<_> = (0..ROWS)
            .flat_map(|row| {
                let y = (row as f32 + 0.5) / ROWS as f32;
                let top = 0.84 * ease(1.0 - y / 0.23);
                let bottom = 0.88 * ease((y - 0.49) / 0.51);
                [r, g, b, (255.0 * top.max(bottom)).round() as u8]
            })
            .collect();
        image::Handle::from_rgba(1, ROWS, pixels)
    })
}

#[derive(Debug)]
pub struct Logo {
    pub size: Size,
    active: image::Handle,
    grayscale: image::Handle,
    dimmed: image::Handle,
}

impl Logo {
    fn load(path: &Path) -> Option<Self> {
        let decoded = ::image::open(path).ok()?;
        let (max_width, max_height) = (1280, 640);
        let decoded = if decoded.width() > max_width || decoded.height() > max_height {
            decoded.resize(max_width, max_height, FilterType::Triangle)
        } else {
            decoded
        };
        let original = decoded.into_rgba8();
        let mut grayscale = original.clone();
        monochrome(&mut grayscale, 255);
        let mut dimmed = original.clone();
        monochrome(&mut dimmed, 32);
        let (width, height) = original.dimensions();
        let handle = |pixels: RgbaImage| image::Handle::from_rgba(width, height, pixels.into_raw());
        Some(Self {
            size: Size::new(width as f32, height as f32),
            active: handle(original),
            grayscale: handle(grayscale),
            dimmed: handle(dimmed),
        })
    }

    pub fn view<'a, Message: 'a>(
        &self,
        size: Size,
        grayscale: f32,
        dim: f32,
    ) -> Element<'a, Message> {
        let layer = |handle: &image::Handle, opacity| {
            image(handle.clone())
                .width(size.width)
                .height(size.height)
                .content_fit(ContentFit::Contain)
                .opacity(opacity)
        };
        if dim >= 1.0 {
            layer(&self.dimmed, 1.0).into()
        } else if dim > 0.0 {
            stack![layer(&self.grayscale, 1.0), layer(&self.dimmed, dim)].into()
        } else if grayscale >= 1.0 {
            layer(&self.grayscale, 1.0).into()
        } else if grayscale > 0.0 {
            stack![layer(&self.active, 1.0), layer(&self.grayscale, grayscale)].into()
        } else {
            layer(&self.active, 1.0).into()
        }
    }
}

fn monochrome(image: &mut RgbaImage, white: u32) {
    for pixel in image.pixels_mut() {
        let [red, green, blue, _] = pixel.0.map(u32::from);
        let luma = (2126 * red + 7152 * green + 722 * blue) / 10_000;
        pixel.0[..3].fill((luma * white / 255) as u8);
    }
}

#[derive(Clone, Debug, Default)]
pub struct ArtworkCache {
    hero: Vec<Arc<Asset<image::Handle>>>,
    logo: Vec<Arc<Asset<Logo>>>,
}

#[derive(Debug)]
struct Asset<T> {
    revision: Revision,
    value: Option<T>,
}

#[derive(Debug, PartialEq, Eq)]
struct Revision {
    path: PathBuf,
    modified: Option<SystemTime>,
    len: u64,
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
}

impl ArtworkCache {
    pub fn refresh(
        &mut self,
        hero: impl IntoIterator<Item = (PathBuf, Metadata)>,
        logo: impl IntoIterator<Item = (PathBuf, Metadata)>,
    ) {
        refresh(&mut self.hero, hero, |path| {
            let pixels = ::image::open(path).ok()?.into_rgba8();
            Some(image::Handle::from_rgba(
                pixels.width(),
                pixels.height(),
                pixels.into_raw(),
            ))
        });
        refresh(&mut self.logo, logo, Logo::load);
    }

    pub fn hero(&self) -> Option<&image::Handle> {
        self.hero.last()?.value.as_ref()
    }

    pub fn logo(&self) -> Option<&Logo> {
        self.logo.last()?.value.as_ref()
    }
}

fn refresh<T>(
    entry: &mut Vec<Arc<Asset<T>>>,
    files: impl IntoIterator<Item = (PathBuf, Metadata)>,
    load: impl Fn(&Path) -> Option<T>,
) {
    let previous = std::mem::take(entry);
    for (path, meta) in files {
        let revision = Revision {
            path,
            modified: meta.modified().ok(),
            len: meta.len(),
            #[cfg(unix)]
            identity: (meta.dev(), meta.ino(), meta.ctime(), meta.ctime_nsec()),
        };
        let asset = previous
            .iter()
            .find(|asset| asset.revision == revision)
            .cloned()
            .unwrap_or_else(|| {
                Arc::new(Asset {
                    value: load(&revision.path),
                    revision,
                })
            });
        let loaded = asset.value.is_some();
        entry.push(asset);
        if loaded {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambient_logo_is_dark_grayscale_with_original_alpha() {
        let mut logo = RgbaImage::from_raw(
            5,
            1,
            vec![
                255, 255, 255, 255, 0, 0, 0, 0, 255, 0, 0, 121, 0, 255, 0, 214, 0, 0, 255, 73,
            ],
        )
        .unwrap();
        monochrome(&mut logo, 32);
        let pixels: Vec<_> = logo.pixels().map(|pixel| pixel.0).collect();
        assert_eq!(pixels[0], [32, 32, 32, 255]);
        assert_eq!(pixels[1], [0, 0, 0, 0]);
        for (pixel, alpha) in pixels[2..].iter().zip([121, 214, 73]) {
            assert_eq!(*pixel, [pixel[0], pixel[0], pixel[0], alpha]);
            assert!((1..32).contains(&pixel[0]));
        }
        assert!(pixels[3][0] > pixels[2][0] && pixels[2][0] > pixels[4][0]);
    }
}
