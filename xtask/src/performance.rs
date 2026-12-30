use super::{
    capture, capture_when, cleanup, expect_title, launch_with_backend, near, png_pixel, read_stamp,
    root, window_id, write_selection, xdotool,
};
use armada_view_core::{THOR_BOTTOM_HEIGHT, THOR_BOTTOM_WIDTH};
use std::fs::{self, File};
use std::io::Write;
use std::process::Command;
use std::thread;
use std::time::Duration;

pub(super) fn preview(backend: &str) -> Result<(), String> {
    launch_with_backend("ambient-mode", backend)?;
    let result = capture_preview();
    let cleaned = cleanup();
    result.and(cleaned)
}

fn capture_preview() -> Result<(), String> {
    let stamp = read_stamp()?.ok_or("no preview instance")?;
    let window = window_id(&stamp.display)?;
    xdotool(&stamp.display, &["windowfocus", &window])?;
    thread::sleep(Duration::from_millis(600));
    let click = |x: f32, y: f32| {
        xdotool(
            &stamp.display,
            &[
                "mousemove",
                &x.to_string(),
                &y.to_string(),
                "sleep",
                "0.25",
                "mousedown",
                "1",
                "sleep",
                "0.25",
                "mouseup",
                "1",
                "sleep",
                "0.4",
                "mousemove",
                &(x + 2.0).to_string(),
                &y.to_string(),
                "mouseup",
                "1",
            ],
        )
    };
    write_selection(&stamp.runtime_dir, 424242, "Midnight Ridge")?;
    expect_title(&stamp.display, "Armada View - 424242 no art")?;
    click(THOR_BOTTOM_WIDTH - 63.0, THOR_BOTTOM_HEIGHT - 63.0)?;
    thread::sleep(Duration::from_millis(300));
    let log_dir = stamp.runtime_dir.join("mangohud/424242");
    fs::create_dir_all(&log_dir).map_err(|err| err.to_string())?;
    let evidence = root()?.join("target/verify-evidence/performance-overlay");
    fs::create_dir_all(&evidence).map_err(|err| err.to_string())?;
    click(542.0, THOR_BOTTOM_HEIGHT - 84.0)?;
    let title = expect_title(&stamp.display, "Armada View - Performance")?;
    click(620.0, 104.0)?;
    let path = log_dir.join("preview.csv");
    for _ in 0..3 {
        let mut log = File::create(&path).map_err(|err| err.to_string())?;
        write_trace(&mut log).map_err(|err| err.to_string())?;
        thread::sleep(Duration::from_millis(400));
        fs::remove_file(&path).map_err(|err| err.to_string())?;
        thread::sleep(Duration::from_millis(400));
    }
    let mut log = File::create(path).map_err(|err| err.to_string())?;
    write_trace(&mut log).map_err(|err| err.to_string())?;
    let screenshot = evidence.join("performance.png");
    for retry in 0..8 {
        log.set_modified(std::time::SystemTime::now())
            .map_err(|err| err.to_string())?;
        xdotool(
            &stamp.display,
            &["mousemove", &(200 + retry * 30).to_string(), "100"],
        )?;
        thread::sleep(Duration::from_millis(160));
        capture(&stamp, &evidence, "performance", &title)?;
        let pixels = Command::new("convert")
            .arg(&screenshot)
            .args(["-crop", "460x105+741+355", "-depth", "8", "rgb:-"])
            .output()
            .map_err(|err| err.to_string())?;
        if pixels.status.success()
            && pixels
                .stdout
                .chunks_exact(3)
                .filter(|rgb| rgb[0] < 80 && rgb[2] > 140 && rgb[2].saturating_sub(rgb[1]) > 35)
                .count()
                > 100
        {
            println!("Preview screenshot at {}", screenshot.display());
            click(1090.0, 100.0)?;
            thread::sleep(super::ambient::TIMEOUT + Duration::from_secs(1));
            expect_title(&stamp.display, "Armada View - Performance")?;
            let capture_page = |name, active_x, inactive_x| {
                capture_when(&stamp, &evidence, name, &title, |image| {
                    let active = png_pixel(image, active_x, 1005)?;
                    let inactive = png_pixel(image, inactive_x, 1005)?;
                    if near(active, [255; 3]) && near(inactive, [146, 151, 156]) {
                        Ok(())
                    } else {
                        Err(format!(
                            "expected white and grey dots, saw {active:?} and {inactive:?}"
                        ))
                    }
                })
            };
            capture_page("cores-idle", 590, 650)?;
            click(650.0, 1005.0)?;
            capture_page("system", 650, 590)?;
            click(148.0, 100.0)?;
            click(600.0, 570.0)?;
            expect_title(&stamp.display, "Armada View - 424242 no art")?;
            return Ok(());
        }
    }
    Err("the frame pacing chart did not render its trace".into())
}

fn write_trace(log: &mut File) -> std::io::Result<()> {
    writeln!(log, "fps,frametime,cpu_load,gpu_load,ram_used,elapsed")?;
    for step in 0..=60 {
        let t = step as f32;
        let noise = ((step * 17 % 11) as f32 - 5.0) / 5.0;
        let spike = match step {
            13 => 5.0,
            24 => 10.0,
            25 => 3.0,
            41 => 13.0,
            42 => 6.0,
            53 => 7.0,
            _ => 0.0,
        };
        let frame = 16.7 + (t * 0.31).sin() * 0.8 + noise + spike;
        let fps = 59.0 + (t * 0.24).sin() * 2.4 - spike * 0.35;
        let cpu = 39.0 + (t * 0.19).sin() * 7.0 + noise * 5.0 + spike;
        let gpu = 82.0 + (t * 0.17).cos() * 7.0 + noise * 4.0 - spike * 0.5;
        let ram = 5.6 + t * 0.008 + (t * 0.12).cos() * 0.04;
        let elapsed = step * 200_000_000u64;
        writeln!(
            log,
            "{fps:.2},{frame:.2},{cpu:.2},{gpu:.2},{ram:.2},{elapsed}"
        )?;
    }
    Ok(())
}
