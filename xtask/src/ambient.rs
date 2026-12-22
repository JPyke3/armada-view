use super::{
    artwork_logo, capture, current_title, expect_title, near, png_pixel, thor_bottom_px, window_id,
    write_bytes, write_selection, xdotool, Instance, HERO_PNG, MOON,
};
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

const TEST_LOGO: &[u8] = include_bytes!("ambient-logo.png");
const COLOR_LOGO_PIXEL: [u8; 3] = [98, 224, 203];
pub(crate) const TIMEOUT: Duration = Duration::from_secs(7);

pub(crate) fn drive(stamp: &Instance, evidence: &Path) -> Result<(), String> {
    let library = stamp.runtime_dir.join("steam/appcache/librarycache");
    let game = library.join("424242");
    write_bytes(&game.join("library_hero.png"), HERO_PNG)?;
    write_bytes(
        &game.join("0123456789abcdef0123456789abcdef01234567/logo.png"),
        TEST_LOGO,
    )?;
    write_selection(&stamp.runtime_dir, 424242, "Midnight Ridge")?;

    let window = window_id(&stamp.display)?;
    let wake_with_mouse = || {
        xdotool(
            &stamp.display,
            &["mousemove", "--window", &window, "80", "80", "click", "1"],
        )
    };
    wake_with_mouse()?;
    let active = expect_title(&stamp.display, "Armada View - 424242")?;
    capture_active(stamp, evidence, "active", &active, &window)?;

    let ambient = expect_title(&stamp.display, "Armada View - 424242 (ambient)")?;
    capture_when(stamp, evidence, "ambient", &ambient, |png| {
        check_black(png, true)
    })?;

    xdotool(&stamp.display, &["windowfocus", "--sync", &window])?;
    xdotool(&stamp.display, &["key", "space"])?;
    expect_title(&stamp.display, &active)?;
    capture_active(stamp, evidence, "awake", &active, &window)?;

    expect_title(&stamp.display, &ambient)?;
    write_bytes(&library.join("424243/library_hero.png"), HERO_PNG)?;
    write_selection(&stamp.runtime_dir, 424243, "No-logo fixture")?;
    let active = expect_title(&stamp.display, "Armada View - 424243")?;
    let black = expect_title(&stamp.display, "Armada View - 424243 (ambient)")?;
    capture_when(stamp, evidence, "black", &black, |png| {
        check_black(png, false)
    })?;
    wake_with_mouse()?;
    expect_title(&stamp.display, &active)?;

    let comparison = evidence.join("active-and-ambient.png");
    let output = Command::new("convert")
        .arg(evidence.join("active.png"))
        .arg(evidence.join("ambient.png"))
        .arg("+append")
        .arg(&comparison)
        .output()
        .map_err(|err| format!("convert: {err}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    println!("ambient-mode ok {}", comparison.display());
    Ok(())
}

fn capture_active(
    stamp: &Instance,
    evidence: &Path,
    name: &str,
    title: &str,
    window: &str,
) -> Result<(), String> {
    let mut x = "80";
    capture_when(stamp, evidence, name, title, |png| {
        x = if x == "80" { "84" } else { "80" };
        xdotool(&stamp.display, &["mousemove", "--window", window, x, "80"])?;
        check_active(png)
    })
}

fn capture_when(
    stamp: &Instance,
    evidence: &Path,
    name: &str,
    expected_title: &str,
    mut check: impl FnMut(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let start = Instant::now();
    let png = evidence.join(format!("{name}.png"));
    loop {
        let title = current_title(&stamp.display)?;
        if title != expected_title {
            return Err(format!(
                "{name} title {title:?}, expected {expected_title:?}"
            ));
        }
        capture(stamp, evidence, name, &title)?;
        match check(&png) {
            Ok(()) => return Ok(()),
            Err(err) if start.elapsed() >= Duration::from_secs(15) => {
                return Err(format!("{name}: {err}"));
            }
            Err(_) => thread::sleep(Duration::from_millis(100)),
        }
    }
}

fn check_active(png: &Path) -> Result<(), String> {
    let moon = png_pixel(png, 620, 261)?;
    let logo = artwork_logo(png, COLOR_LOGO_PIXEL)?;
    if near(moon, MOON) && logo {
        Ok(())
    } else {
        Err(format!(
            "expected hero and color logo, saw moon {moon:?} and logo present={logo}"
        ))
    }
}

fn check_black(png: &Path, has_logo: bool) -> Result<(), String> {
    let output = Command::new("convert")
        .arg(png)
        .args(["-alpha", "off", "-depth", "8", "rgb:-"])
        .output()
        .map_err(|err| format!("convert: {err}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    let (width, height) = thor_bottom_px();
    let (width, height) = (width as usize, height as usize);
    if output.stdout.len() != width * height * 3 {
        return Err(format!("unexpected RGB byte count {}", output.stdout.len()));
    }
    let mut peak = 0;
    let (mut left, mut right) = (width, 0);
    for (index, pixel) in output.stdout.chunks_exact(3).enumerate() {
        if pixel == [0, 0, 0] {
            continue;
        }
        let (x, y) = (index % width, index / width);
        let inside_logo =
            x.abs_diff(width / 2) <= width * 3 / 8 && y.abs_diff(height / 2) <= height / 5;
        if !has_logo
            || !inside_logo
            || pixel[0] != pixel[1]
            || pixel[0] != pixel[2]
            || pixel[0] > 32
        {
            return Err(format!("unexpected ambient pixel {pixel:?} at ({x}, {y})"));
        }
        peak = peak.max(pixel[0]);
        left = left.min(x);
        right = right.max(x);
    }
    if has_logo {
        if peak < 8 {
            return Err(format!("expected a visible dimmed logo, peak was {peak}"));
        }
        if right - left < width / 2 || left.abs_diff(width - 1 - right) > width / 10 {
            return Err(format!(
                "expected a large centered logo, saw columns {left}..={right}"
            ));
        }
    }
    Ok(())
}
