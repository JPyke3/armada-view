use iced::widget::image::Handle;
use image::imageops::FilterType;
use image::RgbaImage;
use std::fs::{self, Metadata};
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const WIDTH: u16 = 440;
pub const HEIGHT: u16 = 180;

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

pub struct Logo {
    pub active: Handle,
    pub ambient: Handle,
}

impl Logo {
    fn load(path: &Path) -> Option<Self> {
        let decoded = image::open(path).ok()?;
        let (max_width, max_height) = (2 * u32::from(WIDTH), 2 * u32::from(HEIGHT));
        let decoded = if decoded.width() > max_width || decoded.height() > max_height {
            decoded.resize(max_width, max_height, FilterType::Triangle)
        } else {
            decoded
        };
        let original = decoded.into_rgba8();
        let mut dimmed = original.clone();
        dim_logo(&mut dimmed);
        let (width, height) = original.dimensions();
        Some(Self {
            active: Handle::from_rgba(width, height, original.into_raw()),
            ambient: Handle::from_rgba(width, height, dimmed.into_raw()),
        })
    }
}

fn dim_logo(image: &mut RgbaImage) {
    for pixel in image.pixels_mut() {
        let [red, green, blue, _] = pixel.0.map(u32::from);
        let luma = (2126 * red + 7152 * green + 722 * blue) / 10_000;
        let dimmed = (luma * 32 / 255) as u8;
        pixel.0[..3].fill(dimmed);
    }
}

#[derive(Default)]
pub struct LogoCache {
    entry: Option<LogoEntry>,
}

struct LogoEntry {
    revision: LogoRevision,
    logo: Option<Logo>,
}

#[derive(PartialEq, Eq)]
struct LogoRevision {
    path: PathBuf,
    modified: Option<SystemTime>,
    len: u64,
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
}

impl LogoCache {
    pub fn refresh(&mut self, file: Option<(PathBuf, Metadata)>) {
        let revision = file.map(|(path, meta)| LogoRevision {
            path,
            modified: meta.modified().ok(),
            len: meta.len(),
            #[cfg(unix)]
            identity: (meta.dev(), meta.ino(), meta.ctime(), meta.ctime_nsec()),
        });
        if self.entry.as_ref().map(|entry| &entry.revision) == revision.as_ref() {
            return;
        }
        self.entry = revision.map(|revision| LogoEntry {
            logo: Logo::load(&revision.path),
            revision,
        });
    }

    pub fn get(&self) -> Option<&Logo> {
        self.entry.as_ref()?.logo.as_ref()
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
        dim_logo(&mut logo);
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
