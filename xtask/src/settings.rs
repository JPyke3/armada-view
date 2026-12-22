use super::{capture, expect_title, window_id, xdotool, Instance};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

const SETTINGS_TITLE: &str = "Armada View - Settings";
const GAME_TITLE: &str = "Armada View - No game";

pub(crate) fn drive(stamp: &Instance, evidence: &Path) -> Result<(), String> {
    let window = window_id(&stamp.display)?;
    xdotool(&stamp.display, &["windowfocus", &window])?;
    let click = |x: u32, y: u32| {
        xdotool(
            &stamp.display,
            &[
                "mousemove",
                "--window",
                &window,
                &x.to_string(),
                &y.to_string(),
                "sleep",
                "0.12",
                "mousedown",
                "1",
                "sleep",
                "0.12",
                "mouseup",
                "1",
                "sleep",
                "0.25",
                "mousemove",
                "--window",
                &window,
                "640",
                "95",
            ],
        )
    };
    expect_title(&stamp.display, GAME_TITLE)?;
    super::wait_for_field(stamp, evidence, "game", GAME_TITLE)?;
    click(1177, 1017)?;
    expect_title(&stamp.display, "Armada View - Apps")?;
    capture(stamp, evidence, "apps", "Armada View - Apps")?;
    click(870, 994)?;
    expect_title(&stamp.display, SETTINGS_TITLE)?;
    capture(stamp, evidence, "settings", SETTINGS_TITLE)?;
    let feed = stamp.runtime_dir.join(super::FEED_FILE);
    super::write_atomic(&feed, "output=on\nsystem=suspended\n")?;
    expect_title(&stamp.display, "Armada View - Suspended")?;
    super::write_atomic(&feed, "output=on\nsystem=awake\n")?;
    expect_title(&stamp.display, SETTINGS_TITLE)?;
    let resumed = evidence.join("resumed.png");
    let start = Instant::now();
    loop {
        capture(stamp, evidence, "resumed", SETTINGS_TITLE)?;
        let apps = super::png_pixel(&resumed, 89, 1014)?;
        let settings = super::png_pixel(&resumed, 741, 1014)?;
        if settings[2] > apps[2] {
            break;
        }
        if start.elapsed() > Duration::from_secs(4) {
            return Err("resuming Settings did not restore its tab highlight".into());
        }
        thread::sleep(Duration::from_millis(100));
    }
    click(190, 753)?;
    capture(stamp, evidence, "displays", SETTINGS_TITLE)?;
    click(256, 293)?;
    capture(stamp, evidence, "ambient-controls", SETTINGS_TITLE)?;
    click(115, 349)?;

    let start = Instant::now();
    let config = stamp.runtime_dir.join("config/armada-view/settings.json");
    while start.elapsed() < Duration::from_secs(5) {
        if std::fs::read_to_string(&config)
            .ok()
            .and_then(|data| serde_json::from_str::<serde_json::Value>(&data).ok())
            .is_some_and(|data| data["ambient_seconds"] == 15)
        {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    let saved =
        std::fs::read_to_string(&config).map_err(|err| format!("{}: {err}", config.display()))?;
    let saved: serde_json::Value = serde_json::from_str(&saved).map_err(|err| err.to_string())?;
    if saved["ambient_seconds"] != 15 {
        return Err("the Displays timeout did not persist as 15 seconds".into());
    }
    click(1177, 1017)?;
    expect_title(&stamp.display, GAME_TITLE)?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(19) {
        if super::current_title(&stamp.display)? == "Armada View - No game (ambient)" {
            click(1177, 1017)?;
            expect_title(&stamp.display, GAME_TITLE)?;
            println!("settings ok; a tap on the Controls corner woke Ambient without opening Apps");
            return Ok(());
        }
        thread::sleep(Duration::from_millis(100));
    }
    Err("the saved timeout did not put the game view in Ambient mode".into())
}
