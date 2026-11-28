use super::{capture, current_title, expect_title, near, png_pixel, window_id, xdotool, Instance};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

const SETTINGS_TITLE: &str = "Armada View - Settings";
const SELECTED: [u8; 3] = [138, 203, 255];
const CHOICE_Y: u32 = 397;
const FIFTEEN_SECONDS_X: u32 = 124;
const ONE_MINUTE_X: u32 = 550;

pub(crate) fn drive(stamp: &Instance, evidence: &Path) -> Result<(), String> {
    let window = window_id(&stamp.display)?;
    let click = |x: u32, y: u32| {
        xdotool(
            &stamp.display,
            &[
                "mousemove",
                "--window",
                &window,
                &x.to_string(),
                &y.to_string(),
                "click",
                "1",
            ],
        )
    };

    let no_game = expect_title(&stamp.display, "Armada View - No game")?;
    capture_with_pixel(stamp, evidence, "apps", &no_game, (1005, 915), [37, 54, 74])?;
    click(1078, 950)?;
    capture_with_pixel(
        stamp,
        evidence,
        "switcher",
        &no_game,
        (1020, 790),
        [37, 54, 74],
    )?;
    click(1020, 790)?;
    expect_title(&stamp.display, SETTINGS_TITLE)?;
    capture_with_pixel(
        stamp,
        evidence,
        "default",
        SETTINGS_TITLE,
        (ONE_MINUTE_X, CHOICE_Y),
        SELECTED,
    )?;

    click(FIFTEEN_SECONDS_X, CHOICE_Y)?;
    capture_with_pixel(
        stamp,
        evidence,
        "settings",
        SETTINGS_TITLE,
        (FIFTEEN_SECONDS_X, CHOICE_Y),
        SELECTED,
    )?;

    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(19) {
        if current_title(&stamp.display)? == "Armada View - No game (ambient)" {
            println!("settings ok {}", evidence.join("settings.png").display());
            return Ok(());
        }
        thread::sleep(Duration::from_millis(100));
    }
    Err(
        "changing the timeout to 15 seconds did not put the open Settings screen in ambient mode"
            .into(),
    )
}

fn capture_with_pixel(
    stamp: &Instance,
    evidence: &Path,
    name: &str,
    title: &str,
    (x, y): (u32, u32),
    expected: [u8; 3],
) -> Result<(), String> {
    let start = Instant::now();
    loop {
        capture(stamp, evidence, name, title)?;
        let pixel = png_pixel(&evidence.join(format!("{name}.png")), x, y)?;
        if near(pixel, expected) {
            return Ok(());
        }
        if start.elapsed() >= Duration::from_secs(10) {
            return Err(format!(
                "{name}: expected {expected:?} at ({x}, {y}), saw {pixel:?}"
            ));
        }
        thread::sleep(Duration::from_millis(100));
    }
}
