use ::image::imageops::FilterType;
use ::image::RgbaImage;
use iced::widget::{image, stack};
use iced::{ContentFit, Element, Size};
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
    hero: Option<Arc<Asset<image::Handle>>>,
    logo: Option<Arc<Asset<Logo>>>,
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
        hero: Option<(PathBuf, Metadata)>,
        logo: Option<(PathBuf, Metadata)>,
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
        self.hero.as_ref()?.value.as_ref()
    }

    pub fn logo(&self) -> Option<&Logo> {
        self.logo.as_ref()?.value.as_ref()
    }
}

fn refresh<T>(
    entry: &mut Option<Arc<Asset<T>>>,
    file: Option<(PathBuf, Metadata)>,
    load: impl FnOnce(&Path) -> Option<T>,
) {
    let revision = file.map(|(path, meta)| Revision {
        path,
        modified: meta.modified().ok(),
        len: meta.len(),
        #[cfg(unix)]
        identity: (meta.dev(), meta.ino(), meta.ctime(), meta.ctime_nsec()),
    });
    if entry.as_ref().map(|entry| &entry.revision) != revision.as_ref() {
        *entry = revision.map(|revision| {
            Arc::new(Asset {
                value: load(&revision.path),
                revision,
            })
        });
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
