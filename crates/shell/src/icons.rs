use iced::widget::{image, Space};
use iced::{ContentFit, Element};
use std::{cell::RefCell, collections::HashMap};

// iced_tiny_skia 0.13 applies the viewport scale twice to SVGs. Remove once fixed upstream.
pub fn icon<'a, Message: 'a>(data: &[u8], size: f32) -> Element<'a, Message> {
    thread_local! {
        static ICONS: RefCell<HashMap<Vec<u8>, image::Handle>> = RefCell::default();
    }
    let handle = ICONS.with(|icons| {
        let mut icons = icons.borrow_mut();
        if let Some(handle) = icons.get(data) {
            return Some(handle.clone());
        }
        let handle = rasterize(data, 96.0)?;
        icons.insert(data.to_vec(), handle.clone());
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
