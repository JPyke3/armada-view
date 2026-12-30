//! One entry point for checks.
//!
//! `cargo xtask ci` formats, lints, tests, exhausts the host machine, and
//! drives the iced window. The feature commands are the same ones the
//! verification skill runs.

mod ambient;
mod performance;
mod settings;

use armada_view_core::{BOTTOM_ENV_FILE, FEED_FILE, THOR_BOTTOM_HEIGHT, THOR_BOTTOM_WIDTH};
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

fn main() {
    let mut args = env::args().skip(1);
    let command = args.next();
    let result = match command.as_deref() {
        Some("ci") => ci(),
        Some("host-check") => host_check(),
        Some("launch") => launch_arg(&mut args),
        Some("doctor") => doctor(),
        Some("drive") => drive_arg(&mut args),
        Some("cleanup") => cleanup(),
        Some("verify") => verify_arg(&mut args),
        Some("proof") => proof(),
        Some("performance-preview") => {
            performance::preview(&env::var("ICED_BACKEND").unwrap_or_else(|_| "wgpu".into()))
        }
        Some("help") | None => {
            print_usage();
            Ok(())
        }
        Some(other) => Err(format!("unknown command {other}")),
    };
    if let Err(err) = result {
        eprintln!("xtask: {err}");
        std::process::exit(1);
    }
}

fn print_usage() {
    println!(
        "\
cargo xtask ci
cargo xtask host-check
cargo xtask launch --fixture <waiting|presenting|absent|dark|suspended|artwork-selected|artwork-missing|ambient-mode>
cargo xtask launch --hardware
cargo xtask doctor
cargo xtask drive <shell-phase|shell-power|steam-focus|artwork-selected|artwork-missing|ambient-mode|settings>
cargo xtask cleanup
cargo xtask verify --feature <shell-phase|shell-power|steam-focus|artwork-selected|artwork-missing|ambient-mode|settings>
cargo xtask verify --all
cargo xtask performance-preview
cargo xtask proof"
    );
}

fn ci() -> Result<(), String> {
    cargo(&["fmt", "--all", "--", "--check"])?;
    cargo(&[
        "clippy",
        "--workspace",
        "--all-targets",
        "--",
        "-D",
        "warnings",
    ])?;
    cargo(&["test", "--workspace"])?;
    host_check()?;
    verify_all()?;
    performance::preview("tiny-skia")
}

fn host_check() -> Result<(), String> {
    cargo(&["test", "-p", "armada-view-core", "--test", "host_machine"])
}

fn launch_arg(args: &mut impl Iterator<Item = String>) -> Result<(), String> {
    match args.next().as_deref() {
        Some("--hardware") => launch_hardware(),
        Some("--fixture") => {
            let fixture = args.next().ok_or("--fixture needs a value")?;
            launch(&fixture)
        }
        Some(other) => Err(format!("launch does not understand {other}")),
        None => Err("launch needs --fixture <name> or --hardware".to_string()),
    }
}

/// Device launch. CI does not call this.
///
/// `system_files/usr/bin/armada-run-bottom` is the client launcher. Usage is
/// `armada-run-bottom [--defaults] -- <command>`. `--defaults` is the Plasma
/// environment, so the view is started without it. The script sources
/// `$XDG_RUNTIME_DIR/armada-bottom-env` and execs the command.
fn launch_hardware() -> Result<(), String> {
    if let Some(existing) = read_stamp()? {
        if pid_alive(existing.pid) {
            return Err(format!(
                "instance {} is already running; refusing to start another",
                existing.pid
            ));
        }
    }
    let _ = cleanup();
    let launcher = command_on_path("armada-run-bottom").ok_or(
        "armada-run-bottom is not on PATH. On an Armada device it is /usr/bin/armada-run-bottom. CI launch uses --fixture and Xvfb.",
    )?;
    cargo(&["build", "-p", "armada-view"])?;
    let binary = root()?.join("target/debug/armada-view");
    let log_dir = root()?.join("target/verify-run/hardware");
    fs::create_dir_all(&log_dir).map_err(|err| err.to_string())?;
    let shell_log = fs::File::create(log_dir.join("shell.log")).map_err(|err| err.to_string())?;
    let mut child = Command::new(&launcher)
        .arg("--")
        .arg(&binary)
        .stdin(Stdio::null())
        .stdout(Stdio::from(
            shell_log.try_clone().map_err(|err| err.to_string())?,
        ))
        .stderr(Stdio::from(shell_log))
        .spawn()
        .map_err(|err| format!("starting {}: {err}", launcher.display()))?;
    thread::sleep(Duration::from_millis(300));
    if let Some(status) = child.try_wait().map_err(|err| err.to_string())? {
        let log = fs::read_to_string(log_dir.join("shell.log")).unwrap_or_default();
        return Err(format!(
            "armada-run-bottom -- {} exited {status}\n--- shell.log ---\n{log}",
            binary.display()
        ));
    }
    let pid = child.id();
    let stamp = Instance {
        pid,
        xvfb_pid: 0,
        display: String::new(),
        runtime_dir: log_dir,
        fixture: "hardware".to_string(),
    };
    write_stamp(&stamp)?;
    println!(
        "launched pid {pid} with armada-run-bottom -- {}",
        binary.display()
    );
    Ok(())
}

fn command_on_path(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    env::split_paths(&path).find_map(|dir| {
        let candidate = dir.join(name);
        candidate.is_file().then_some(candidate)
    })
}

fn drive_arg(args: &mut impl Iterator<Item = String>) -> Result<(), String> {
    let feature = args.next().ok_or("drive needs a feature id")?;
    drive(&feature)
}

fn verify_arg(args: &mut impl Iterator<Item = String>) -> Result<(), String> {
    match args.next().as_deref() {
        Some("--all") => verify_all(),
        Some("--feature") => {
            let feature = args.next().ok_or("verify --feature needs a feature id")?;
            verify(&feature)
        }
        Some(other) => Err(format!("verify does not understand {other}")),
        None => Err("verify needs --feature <id> or --all".to_string()),
    }
}

fn verify_all() -> Result<(), String> {
    for feature in [
        "shell-phase",
        "shell-power",
        "steam-focus",
        "artwork-selected",
        "artwork-missing",
        "ambient-mode",
        "settings",
    ] {
        verify(feature)?;
    }
    Ok(())
}

fn verify(feature: &str) -> Result<(), String> {
    let fixture = fixture_for(feature)?;
    let ran = (|| {
        if matches!(feature, "ambient-mode" | "settings") {
            launch_with_backend(fixture, "wgpu")?;
        } else {
            launch(fixture)?;
        }
        doctor()?;
        drive(feature)
    })();
    let cleaned = cleanup();
    match (ran, cleaned) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(err), Ok(())) => Err(err),
        (Ok(()), Err(err)) => Err(err),
        (Err(err), Err(cleanup_err)) => Err(format!("{err}; cleanup: {cleanup_err}")),
    }
}

fn launch(fixture: &str) -> Result<(), String> {
    launch_with_backend(fixture, "tiny-skia")
}

fn launch_with_backend(fixture: &str, backend: &str) -> Result<(), String> {
    require_tools()?;
    if let Some(existing) = read_stamp()? {
        if pid_alive(existing.pid) {
            return Err(format!(
                "instance {} is already running; refusing to start another",
                existing.pid
            ));
        }
    }
    let _ = cleanup();
    let label = fixture_label(fixture)?;
    let runtime = root()?.join("target/verify-run/runtime");
    if runtime.exists() {
        fs::remove_dir_all(&runtime).map_err(|err| err.to_string())?;
    }
    fs::create_dir_all(&runtime).map_err(|err| err.to_string())?;
    write_fixture(&runtime, fixture)?;
    cargo(&["build", "-p", "armada-view"])?;

    let display_path = runtime.join("display-number");
    let display_file = fs::File::create(&display_path).map_err(|err| err.to_string())?;
    let log_path = runtime.join("xvfb.log");
    let xvfb_log = fs::File::create(&log_path).map_err(|err| err.to_string())?;
    let mut xvfb = Command::new("Xvfb")
        .args([
            "-noreset",
            "-displayfd",
            "1",
            "-screen",
            "0",
            &format!("{THOR_BOTTOM_WIDTH}x{THOR_BOTTOM_HEIGHT}x24"),
            "-nolisten",
            "tcp",
        ])
        .stdin(Stdio::null())
        .stdout(display_file)
        .stderr(Stdio::from(xvfb_log))
        .spawn()
        .map_err(|err| format!("starting Xvfb: {err}"))?;
    let display_num = wait_for_display(&mut xvfb, &display_path).map_err(|err| {
        if let Ok(None) = xvfb.try_wait() {
            kill_pid(xvfb.id());
        }
        let log = fs::read_to_string(log_path).unwrap_or_default();
        format!("{err}\n--- xvfb.log ---\n{log}")
    })?;
    let display = format!(":{display_num}");

    let steam_root = runtime.join("steam");
    fs::create_dir_all(&steam_root).map_err(|err| err.to_string())?;
    let shell_log = fs::File::create(runtime.join("shell.log")).map_err(|err| err.to_string())?;
    let binary = root()?.join("target/debug/armada-view");
    let mut command = Command::new(&binary);
    command
        .env("DISPLAY", &display)
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("XDG_CONFIG_HOME", runtime.join("config"))
        .env("ARMADA_VIEW_RUNTIME_DIR", &runtime)
        .env("ARMADA_VIEW_DEVICE_ENV", runtime.join("device-env"))
        .env("ARMADA_VIEW_STEAM_ROOT", &steam_root)
        .env("ARMADA_VIEW_STEAM_FOCUS", runtime.join("view-focus"))
        .env("ARMADA_VIEW_STEAM_TARGETS", runtime.join("targets"))
        .env_remove("ARMADA_VIEW_STEAM_REGISTRY")
        .env_remove("ARMADA_VIEW_STEAM_PROC")
        .env("WINIT_UNIX_BACKEND", "x11")
        .env("ICED_BACKEND", backend)
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("ARMADA_VIEW_SELECTION")
        .env_remove("ARMADA_VIEW_AMBIENT_SECONDS")
        .env("ARMADA_VIEW_MANGOHUD_LOG_DIR", runtime.join("mangohud"))
        .env(
            "ARMADA_VIEW_CONTROL_SOCKET",
            runtime.join("no-control.sock"),
        )
        .stdin(Stdio::null())
        .stdout(Stdio::from(
            shell_log.try_clone().map_err(|err| err.to_string())?,
        ))
        .stderr(Stdio::from(shell_log));
    if matches!(
        fixture,
        "artwork-selected" | "artwork-missing" | "ambient-mode"
    ) {
        command.env("ARMADA_VIEW_SELECTION", runtime.join("selection"));
    }
    if fixture == "ambient-mode" {
        command.env(
            "ARMADA_VIEW_AMBIENT_SECONDS",
            ambient::TIMEOUT.as_secs().to_string(),
        );
    }
    let child = command
        .spawn()
        .map_err(|err| format!("starting armada-view: {err}"))?;

    let stamp = Instance {
        pid: child.id(),
        xvfb_pid: xvfb.id(),
        display,
        runtime_dir: runtime,
        fixture: fixture.to_string(),
    };
    write_stamp(&stamp)?;
    if let Err(err) = wait_title(&stamp.display, label) {
        let log = fs::read_to_string(stamp.runtime_dir.join("shell.log")).unwrap_or_default();
        let _ = cleanup();
        return Err(format!("{err}\n--- shell.log ---\n{log}"));
    }
    println!(
        "launched pid {} on {} fixture {fixture}",
        stamp.pid, stamp.display
    );
    Ok(())
}

fn doctor() -> Result<(), String> {
    let stamp = read_stamp()?.ok_or("no instance stamp; run launch first")?;
    if !pid_alive(stamp.pid) {
        return Err(format!("pid {} is not running", stamp.pid));
    }
    let cmdline =
        fs::read(format!("/proc/{}/cmdline", stamp.pid)).map_err(|err| err.to_string())?;
    let cmdline = String::from_utf8_lossy(&cmdline);
    if !cmdline.contains("armada-view") {
        return Err(format!("pid {} is not armada-view", stamp.pid));
    }
    if stamp.fixture == "hardware" {
        let environ = proc_environ(stamp.pid)?;
        let wayland = environ.get("WAYLAND_DISPLAY").ok_or(
            "hardware instance has no WAYLAND_DISPLAY. armada-run-bottom did not source armada-bottom-env",
        )?;
        println!(
            "ok pid {} launcher armada-run-bottom wayland {wayland}",
            stamp.pid
        );
        return Ok(());
    }
    let environ = proc_environ(stamp.pid)?;
    let runtime = environ
        .get("ARMADA_VIEW_RUNTIME_DIR")
        .ok_or("process is missing ARMADA_VIEW_RUNTIME_DIR")?;
    if Path::new(runtime) != stamp.runtime_dir {
        return Err(format!(
            "runtime dir is {runtime}, stamp says {}",
            stamp.runtime_dir.display()
        ));
    }
    if environ.get("DISPLAY") != Some(&stamp.display) {
        return Err("process DISPLAY does not match the stamp".to_string());
    }
    if environ.contains_key("WAYLAND_DISPLAY") {
        return Err("process has WAYLAND_DISPLAY set; the harness must leave it unset".to_string());
    }
    let title = wait_title(&stamp.display, "Armada View")?;
    println!(
        "ok pid {} display {} runtime {} fixture {} title {title}",
        stamp.pid,
        stamp.display,
        stamp.runtime_dir.display(),
        stamp.fixture
    );
    Ok(())
}

fn drive(feature: &str) -> Result<(), String> {
    let stamp = read_stamp()?.ok_or("no instance stamp; run launch first")?;
    if stamp.display.is_empty() {
        return Err(
            "this instance was started with armada-run-bottom. drive and verify use an Xvfb fixture."
                .to_string(),
        );
    }
    let evidence = root()?.join("target/verify-evidence").join(feature);
    fs::create_dir_all(&evidence).map_err(|err| err.to_string())?;
    match feature {
        "shell-phase" => drive_phase(&stamp, &evidence),
        "shell-power" => drive_power(&stamp, &evidence),
        "steam-focus" => drive_steam_focus(&stamp, &evidence),
        "artwork-selected" => drive_artwork_selected(&stamp, &evidence),
        "artwork-missing" => drive_artwork_missing(&stamp, &evidence),
        "ambient-mode" => ambient::drive(&stamp, &evidence),
        "settings" => settings::drive(&stamp, &evidence),
        other => Err(format!("unknown feature {other}")),
    }
}

fn drive_phase(stamp: &Instance, evidence: &Path) -> Result<(), String> {
    let before = expect_title(&stamp.display, "Armada View - Waiting for bottom screen")?;
    capture_quiet(stamp, evidence, "before", &before, None)?;
    write_atomic(&stamp.runtime_dir.join(BOTTOM_ENV_FILE), &bottom_env())?;
    let after = expect_title(&stamp.display, "Armada View - No game")?;
    capture_quiet(
        stamp,
        evidence,
        "after",
        &after,
        Some(&evidence.join("before.png")),
    )?;
    println!("shell-phase ok");
    Ok(())
}

fn drive_power(stamp: &Instance, evidence: &Path) -> Result<(), String> {
    let before = expect_title(&stamp.display, "Armada View - No game")?;
    capture_quiet(stamp, evidence, "awake", &before, None)?;
    write_atomic(
        &stamp.runtime_dir.join(FEED_FILE),
        "output=on\nsystem=suspended\n",
    )?;
    let suspended = expect_title(&stamp.display, "Armada View - Suspended")?;
    capture_quiet(
        stamp,
        evidence,
        "suspended",
        &suspended,
        Some(&evidence.join("awake.png")),
    )?;
    write_atomic(
        &stamp.runtime_dir.join(FEED_FILE),
        "output=on\nsystem=awake\n",
    )?;
    let resumed = expect_title(&stamp.display, "Armada View - No game")?;
    capture_quiet(
        stamp,
        evidence,
        "resumed",
        &resumed,
        Some(&evidence.join("suspended.png")),
    )?;
    println!("shell-power ok");
    Ok(())
}

fn drive_steam_focus(stamp: &Instance, evidence: &Path) -> Result<(), String> {
    let focus = stamp.runtime_dir.join("view-focus");
    let registry = stamp.runtime_dir.join("steam/registry.vdf");
    let route = stamp.runtime_dir.join("targets");
    let display = &stamp.display;
    write_atomic(
        &route,
        r#"[{"title":"SharedJSContext","url":"https://steamloopback.host/routes/library/app/620"}]"#,
    )?;
    expect_title(display, "Armada View - 620 no art")?;
    write_atomic(&focus, r#"{"appid":730,"name":"Counter-Strike 2"}"#)?;
    while_focused(&focus, || {
        let title = expect_title(display, "Armada View - 730 no art")?;
        wait_for_missing(stamp, evidence, &title)
    })?;
    let hero = stamp
        .runtime_dir
        .join("steam/appcache/librarycache/570/library_hero.png");
    write_bytes(&hero, HERO_PNG)?;
    for id in 541..=570 {
        write_atomic(&focus, &format!(r#"{{"appid":{id}}}"#))?;
    }
    while_focused(&focus, || {
        let title = expect_title(display, "Armada View - 570")?;
        wait_for_hero(stamp, evidence, "highlight", &title, false)
    })?;
    let grid = stamp.runtime_dir.join("steam/userdata/77/config/grid");
    write_bytes(&grid.join("4294967295_hero.png"), HERO_PNG)?;
    write_bytes(&grid.join("4294967295_logo.png"), LOGO_PNG)?;
    write_atomic(&focus, r#"{"appid":4294967295,"account":77}"#)?;
    while_focused(&focus, || {
        let title = expect_title(display, "Armada View - 4294967295")?;
        wait_for_hero(stamp, evidence, "shortcut", &title, true)
    })?;
    write_atomic(&focus, r#"{"appid":4294967295,"account":78}"#)?;
    while_focused(&focus, || {
        expect_title(display, "Armada View - 4294967295 no art")?;
        write_atomic(&registry, r#""RunningAppID" "440""#)?;
        expect_title(display, "Armada View - 440 no art")?;
        Ok(())
    })?;
    write_atomic(&focus, r#"{"appid":0,"account":78}"#)?;
    write_atomic(&registry, r#""RunningAppID" "0""#)?;
    while_focused(&focus, || {
        expect_title(display, "Armada View - 4294967295 no art").map(drop)
    })?;
    write_atomic(&focus, r#"{"appid":0,"account":79}"#)?;
    while_focused(&focus, || {
        expect_title(display, "Armada View - No game").map(drop)
    })?;
    expect_title(display, "Armada View - 620 no art")?;
    println!(
        "steam-focus ok (grid, running game, last selection, account change and stale fallback)"
    );
    Ok(())
}

fn while_focused(path: &Path, verify: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    let file = fs::File::open(path).map_err(|err| err.to_string())?;
    thread::scope(|scope| {
        let (_keep_alive, done) = std::sync::mpsc::channel::<()>();
        scope.spawn(move || {
            while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
                done.recv_timeout(Duration::from_millis(750))
            {
                file.set_modified(std::time::SystemTime::now()).unwrap();
            }
        });
        verify()
    })
}

fn drive_artwork_selected(stamp: &Instance, evidence: &Path) -> Result<(), String> {
    let cache = stamp.runtime_dir.join("steam/appcache/librarycache/570");
    let hero = cache.join("0123456789abcdef0123456789abcdef01234567/library_hero.png");
    write_bytes(&hero, HERO_PNG)?;
    write_selection(&stamp.runtime_dir, 570, "Dota 2")?;
    let title = expect_title(&stamp.display, "Armada View - 570")?;
    wait_for_hero(stamp, evidence, "selected-without-logo", &title, false)?;
    write_bytes(&cache.join("logo.png"), LOGO_PNG)?;
    wait_for_hero(stamp, evidence, "selected", &title, true)?;
    println!("artwork-selected ok (hashed Steam hero)");
    Ok(())
}

fn wait_for_field(
    stamp: &Instance,
    evidence: &Path,
    name: &str,
    title: &str,
) -> Result<(), String> {
    let start = Instant::now();
    let png = evidence.join(format!("{name}.png"));
    let mut last = String::from("no capture");
    while start.elapsed() < Duration::from_secs(4) {
        capture(stamp, evidence, name, title)?;
        if painted_quiet(&png)? {
            return Ok(());
        }
        let pixel = png_pixel(&png, 40, 40)?;
        last = format!("{pixel:?}");
        thread::sleep(Duration::from_millis(100));
    }
    Err(format!(
        "{name} screenshot was not the game-mode field ({last})"
    ))
}

fn wait_for_hero(
    stamp: &Instance,
    evidence: &Path,
    name: &str,
    title: &str,
    show_logo: bool,
) -> Result<(), String> {
    let start = Instant::now();
    let png = evidence.join(format!("{name}.png"));
    let mut last = String::from("no capture");
    while start.elapsed() < Duration::from_secs(15) {
        capture(stamp, evidence, name, title)?;
        let moon = png_pixel(&png, 620, 261)?;
        let logo = artwork_logo(&png, LOGO_COLOR)?;
        let mean = png_mean(&png)?;
        let size = png_size(&png)?;
        if near(moon, MOON) && logo == show_logo && mean > 0.14 && size == thor_bottom_px() {
            return Ok(());
        }
        last = format!("size {size:?} mean {mean:.3} moon {moon:?} logo {logo}");
        thread::sleep(Duration::from_millis(100));
    }
    Err(format!(
        "{name} screenshot did not match the hero with logo={show_logo} ({last})"
    ))
}

const MOON: [u8; 3] = [0xf7, 0xf3, 0xea];
const LOGO_COLOR: [u8; 3] = [0xf8, 0x37, 0xab];
const FIELD: [u8; 3] = [0x0e, 0x14, 0x1b];

fn artwork_logo(png: &Path, color: [u8; 3]) -> Result<bool, String> {
    let output = Command::new("convert")
        .arg(png)
        .args([
            "-alpha",
            "off",
            "-crop",
            "560x330+24+670",
            "+repage",
            "-depth",
            "8",
            "rgb:-",
        ])
        .output()
        .map_err(|err| format!("convert: {err}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    Ok(output
        .stdout
        .chunks_exact(3)
        .any(|pixel| near([pixel[0], pixel[1], pixel[2]], color)))
}

fn wait_for_missing(stamp: &Instance, evidence: &Path, title: &str) -> Result<(), String> {
    let start = Instant::now();
    let png = evidence.join("missing.png");
    let selected = evidence.join("selected.png");
    let mut last = String::from("no capture");
    while start.elapsed() < Duration::from_secs(4) {
        capture(stamp, evidence, "missing", title)?;
        let corner = png_pixel(&png, 40, 40)?;
        let moon = png_pixel(&png, 620, 261)?;
        let mean = png_mean(&png)?;
        let size = png_size(&png)?;
        let (_, peak) = label_band(&png, "500x160+370+460")?;
        let same = selected.exists() && same_bytes(&png, &selected)?;
        if near(corner, FIELD)
            && !near(moon, MOON)
            && mean < 0.12
            && !same
            && size == thor_bottom_px()
            && peak > 0.9
        {
            return Ok(());
        }
        last = format!(
            "size {size:?} mean {mean:.3} corner {corner:?} moon {moon:?} peak {peak:.3} same_as_selected {same}"
        );
        thread::sleep(Duration::from_millis(100));
    }
    Err(format!(
        "missing-art screenshot did not show the white game name ({last})"
    ))
}

fn assert_distinct(paths: &[PathBuf]) -> Result<(), String> {
    for (index, left) in paths.iter().enumerate() {
        for right in paths.iter().skip(index + 1) {
            if same_bytes(left, right)? {
                return Err(format!(
                    "{} and {} are the same capture",
                    left.display(),
                    right.display()
                ));
            }
        }
    }
    Ok(())
}

fn same_bytes(left: &Path, right: &Path) -> Result<bool, String> {
    let left = fs::read(left).map_err(|err| format!("{}: {err}", left.display()))?;
    let right = fs::read(right).map_err(|err| format!("{}: {err}", right.display()))?;
    Ok(left == right)
}

fn near(actual: [u8; 3], expected: [u8; 3]) -> bool {
    actual
        .iter()
        .zip(expected)
        .all(|(got, want)| got.abs_diff(want) <= 12)
}

fn thor_bottom_px() -> (u32, u32) {
    (THOR_BOTTOM_WIDTH as u32, THOR_BOTTOM_HEIGHT as u32)
}

fn png_size(path: &Path) -> Result<(u32, u32), String> {
    let output = Command::new("convert")
        .arg(path)
        .args(["-format", "%w %h", "info:"])
        .output()
        .map_err(|err| format!("convert: {err}"))?;
    if !output.status.success() {
        return Err(format!(
            "convert size failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut parts = text.split_whitespace();
    let width = parts
        .next()
        .ok_or("convert size missing width")?
        .parse()
        .map_err(|_| format!("convert size {text}"))?;
    let height = parts
        .next()
        .ok_or("convert size missing height")?
        .parse()
        .map_err(|_| format!("convert size {text}"))?;
    Ok((width, height))
}

fn png_mean(path: &Path) -> Result<f32, String> {
    // `%[fx:mean]` averages alpha too. An opaque dark frame then looks like 0.31,
    // the same ballpark as the hero. Drop alpha and average the color channels.
    let output = Command::new("convert")
        .arg(path)
        .args(["-alpha", "off", "-format", "%[fx:mean]", "info:"])
        .output()
        .map_err(|err| format!("convert: {err}"))?;
    if !output.status.success() {
        return Err(format!(
            "convert mean failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .map_err(|_| format!("convert mean {}", String::from_utf8_lossy(&output.stdout)))
}

fn png_pixel(path: &Path, x: u32, y: u32) -> Result<[u8; 3], String> {
    let output = Command::new("convert")
        .arg(path)
        .args(["-format", &format!("%[hex:p{{{x},{y}}}]"), "info:"])
        .output()
        .map_err(|err| format!("convert: {err}"))?;
    if !output.status.success() {
        return Err(format!(
            "convert failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let text = text.trim();
    if text.len() < 6 {
        return Err(format!("convert pixel {text:?} is too short"));
    }
    let channel = |range: std::ops::Range<usize>| {
        u8::from_str_radix(&text[range], 16).map_err(|_| format!("convert pixel {text}"))
    };
    Ok([channel(0..2)?, channel(2..4)?, channel(4..6)?])
}

fn proof() -> Result<(), String> {
    let artifacts = PathBuf::from("/opt/cursor/artifacts");
    fs::create_dir_all(&artifacts).map_err(|err| err.to_string())?;
    let ran = (|| {
        launch("artwork-selected")?;
        let stamp = read_stamp()?.ok_or("proof launch left no stamp")?;
        let evidence = root()?.join("target/verify-evidence/proof");
        fs::create_dir_all(&evidence).map_err(|err| err.to_string())?;
        let none = expect_title(&stamp.display, "Armada View - No game")?;
        wait_for_field(&stamp, &evidence, "no-game", &none)?;
        let video = artifacts.join("selection-change.mp4");
        let video_arg = video.to_string_lossy().into_owned();
        let mut ffmpeg = Command::new("ffmpeg")
            .args([
                "-y",
                "-f",
                "x11grab",
                "-framerate",
                "10",
                "-video_size",
                &format!("{THOR_BOTTOM_WIDTH}x{THOR_BOTTOM_HEIGHT}"),
                "-i",
                &stamp.display,
                "-pix_fmt",
                "yuv420p",
                &video_arg,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::from(
                fs::File::create(evidence.join("ffmpeg.log")).map_err(|err| err.to_string())?,
            ))
            .spawn()
            .map_err(|err| format!("ffmpeg: {err}"))?;
        thread::sleep(Duration::from_millis(600));
        drive_artwork_selected(&stamp, &evidence)?;
        thread::sleep(Duration::from_millis(900));
        write_selection(&stamp.runtime_dir, 730, "Counter-Strike 2")?;
        let missing = expect_title(&stamp.display, "Armada View - 730 no art")?;
        wait_for_missing(&stamp, &evidence, &missing)?;
        thread::sleep(Duration::from_millis(900));
        let _ = Command::new("kill")
            .args(["-INT", &ffmpeg.id().to_string()])
            .status();
        let _ = ffmpeg.wait();
        copy_proof(
            &evidence.join("no-game.png"),
            &artifacts.join("no-game.png"),
        )?;
        copy_proof(
            &evidence.join("selected.png"),
            &artifacts.join("selected-game.png"),
        )?;
        copy_proof(
            &evidence.join("missing.png"),
            &artifacts.join("missing-art.png"),
        )?;
        assert_distinct(&[
            evidence.join("no-game.png"),
            evidence.join("selected.png"),
            evidence.join("missing.png"),
        ])?;
        let meta = fs::metadata(&video).map_err(|err| err.to_string())?;
        if meta.len() < 1024 {
            return Err(format!("video is only {} bytes", meta.len()));
        }
        println!("proof ok {}", video.display());
        Ok(())
    })();
    let cleaned = cleanup();
    match (ran, cleaned) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(err), Ok(())) => Err(err),
        (Ok(()), Err(err)) => Err(err),
        (Err(err), Err(cleanup_err)) => Err(format!("{err}; cleanup: {cleanup_err}")),
    }
}

fn copy_proof(from: &Path, to: &Path) -> Result<(), String> {
    fs::copy(from, to).map_err(|err| format!("copy {}: {err}", from.display()))?;
    Ok(())
}

fn drive_artwork_missing(stamp: &Instance, evidence: &Path) -> Result<(), String> {
    write_selection(&stamp.runtime_dir, 730, "Counter-Strike 2")?;
    let title = expect_title(&stamp.display, "Armada View - 730 no art")?;
    wait_for_missing(stamp, evidence, &title)?;
    println!("artwork-missing ok");
    Ok(())
}

fn write_selection(runtime: &Path, appid: u32, name: &str) -> Result<(), String> {
    write_atomic(
        &runtime.join("selection"),
        &format!("appid={appid}\nname={name}\n"),
    )
}

fn cleanup() -> Result<(), String> {
    let Some(stamp) = read_stamp()? else {
        return Ok(());
    };
    kill_pid(stamp.pid);
    if stamp.xvfb_pid != 0 {
        kill_pid(stamp.xvfb_pid);
    }
    if stamp.runtime_dir.exists() {
        fs::remove_dir_all(&stamp.runtime_dir).map_err(|err| err.to_string())?;
    }
    let path = stamp_path()?;
    if path.exists() {
        fs::remove_file(&path).map_err(|err| err.to_string())?;
    }
    println!("cleaned pid {} and xvfb {}", stamp.pid, stamp.xvfb_pid);
    Ok(())
}

/// Quiet labels share one field and one gray ink. The first `import` of an
/// Xvfb window is black, and the title changes before the next frame, so a
/// single capture can show the previous label. Wait until the field is
/// painted and, when `previous` is set, until those pixels differ.
fn capture_quiet(
    stamp: &Instance,
    evidence: &Path,
    name: &str,
    title: &str,
    previous: Option<&Path>,
) -> Result<(), String> {
    let start = Instant::now();
    let png = evidence.join(format!("{name}.png"));
    let mut last = String::from("no capture");
    while start.elapsed() < Duration::from_secs(8) {
        capture(stamp, evidence, name, title)?;
        let same = match previous {
            Some(prior) if prior.exists() => same_bytes(&png, prior)?,
            _ => false,
        };
        let quiet = painted_quiet(&png)?;
        if quiet && !same {
            return Ok(());
        }
        last = format!("quiet {quiet} same_as_previous {same}");
        thread::sleep(Duration::from_millis(100));
    }
    Err(format!(
        "{name} screenshot did not show a new quiet label ({last})"
    ))
}

fn painted_quiet(path: &Path) -> Result<bool, String> {
    let corner = png_pixel(path, 40, 40)?;
    if !near(corner, FIELD) || png_size(path)? != thor_bottom_px() {
        return Ok(false);
    }
    let (spread, peak) = label_band(path, "1120x430+50+430")?;
    Ok(spread > 0.02 && peak > 0.4)
}

fn label_band(path: &Path, area: &str) -> Result<(f32, f32), String> {
    let output = Command::new("convert")
        .arg(path)
        .args([
            "-alpha",
            "off",
            "-crop",
            area,
            "+repage",
            "-format",
            "%[fx:standard_deviation] %[fx:maxima]",
            "info:",
        ])
        .output()
        .map_err(|err| format!("convert: {err}"))?;
    if !output.status.success() {
        return Err(format!(
            "convert band failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut parts = text.split_whitespace();
    let spread = parts
        .next()
        .ok_or_else(|| format!("convert band {text}"))?
        .parse()
        .map_err(|_| format!("convert band {text}"))?;
    let peak = parts
        .next()
        .ok_or_else(|| format!("convert band {text}"))?
        .parse()
        .map_err(|_| format!("convert band {text}"))?;
    Ok((spread, peak))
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

fn capture(stamp: &Instance, evidence: &Path, name: &str, title: &str) -> Result<(), String> {
    let title_path = evidence.join(format!("{name}.title.txt"));
    fs::write(&title_path, format!("{title}\n")).map_err(|err| err.to_string())?;
    let window = window_id(&stamp.display)?;
    let png = evidence.join(format!("{name}.png"));
    if png.exists() {
        fs::remove_file(&png).map_err(|err| err.to_string())?;
    }
    let output = Command::new("import")
        .env("DISPLAY", &stamp.display)
        .args(["-window", &window, &format!("png32:{}", png.display())])
        .output()
        .map_err(|err| format!("import: {err}"))?;
    if !output.status.success() {
        return Err(format!(
            "import failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let meta = fs::metadata(&png).map_err(|err| err.to_string())?;
    if meta.len() < 1024 {
        return Err(format!("{} is only {} bytes", png.display(), meta.len()));
    }
    let mut log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(evidence.join("actions.log"))
        .map_err(|err| err.to_string())?;
    writeln!(log, "{name} title {title} png {}", png.display()).map_err(|err| err.to_string())?;
    Ok(())
}

fn expect_title(display: &str, expected: &str) -> Result<String, String> {
    let start = Instant::now();
    let mut last = String::from("<no window>");
    while start.elapsed() < Duration::from_secs(8) {
        if let Ok(title) = current_title(display) {
            if title == expected {
                return Ok(title);
            }
            last = title;
        }
        thread::sleep(Duration::from_millis(100));
    }
    Err(format!("title {last:?} never became {expected:?}"))
}

fn wait_title(display: &str, needle: &str) -> Result<String, String> {
    let start = Instant::now();
    let mut last = String::from("<no window>");
    while start.elapsed() < Duration::from_secs(8) {
        if let Ok(title) = current_title(display) {
            last = title.clone();
            if title.contains(needle) {
                return Ok(title);
            }
        }
        thread::sleep(Duration::from_millis(100));
    }
    Err(format!("title {last:?} never contained {needle:?}"))
}

fn current_title(display: &str) -> Result<String, String> {
    let id = window_id(display)?;
    xdotool(display, &["getwindowname", &id])
}

fn window_id(display: &str) -> Result<String, String> {
    let output = Command::new("xdotool")
        .env("DISPLAY", display)
        .args(["search", "--onlyvisible", "--name", "Armada View"])
        .output()
        .map_err(|err| err.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    output
        .stdout
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .next_back()
        .map(|line| String::from_utf8_lossy(line).trim().to_string())
        .filter(|line| !line.is_empty())
        .ok_or_else(|| "no Armada View window".to_string())
}

fn xdotool(display: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new("xdotool")
        .env("DISPLAY", display)
        .args(args)
        .output()
        .map_err(|err| err.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "xdotool {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn write_fixture(runtime: &Path, fixture: &str) -> Result<(), String> {
    let device = match fixture {
        "waiting" | "presenting" | "dark" | "suspended" | "artwork-selected" | "ambient-mode"
        | "artwork-missing" => thor_device(),
        "absent" => odin_device(),
        other => return Err(format!("unknown fixture {other}")),
    };
    write_atomic(&runtime.join("device-env"), &device)?;
    if matches!(
        fixture,
        "presenting"
            | "dark"
            | "suspended"
            | "artwork-selected"
            | "artwork-missing"
            | "ambient-mode"
    ) {
        write_atomic(&runtime.join(BOTTOM_ENV_FILE), &bottom_env())?;
    }
    if fixture == "dark" {
        write_atomic(&runtime.join(FEED_FILE), "output=off\nsystem=awake\n")?;
    }
    if fixture == "suspended" {
        write_atomic(&runtime.join(FEED_FILE), "output=on\nsystem=suspended\n")?;
    }
    Ok(())
}

fn fixture_for(feature: &str) -> Result<&'static str, String> {
    Ok(match feature {
        "shell-phase" => "waiting",
        "shell-power" | "steam-focus" => "presenting",
        "artwork-selected" => "artwork-selected",
        "artwork-missing" => "artwork-missing",
        "ambient-mode" => "ambient-mode",
        "settings" => "presenting",
        other => return Err(format!("unknown feature {other}")),
    })
}

fn fixture_label(fixture: &str) -> Result<&'static str, String> {
    Ok(match fixture {
        "waiting" => "Waiting for bottom screen",
        "presenting" | "artwork-selected" | "artwork-missing" | "ambient-mode" => "No game",
        "absent" => "No second screen",
        "dark" => "Bottom screen off",
        "suspended" => "Suspended",
        other => return Err(format!("unknown fixture {other}")),
    })
}

fn thor_device() -> String {
    format!(
        "{}{}{}{}{}",
        assign("ARMADA_DEVICE_ID", "ayn-thor"),
        assign("ARMADA_DEVICE_NAME", "AYN Thor"),
        assign("ARMADA_SECONDARY_CONNECTOR", "DSI-1"),
        assign("ARMADA_SECONDARY_TOUCHSCREEN", "bottom_touchscreen"),
        assign("ARMADA_PANEL_ORIENTATION", "right"),
    )
}

fn odin_device() -> String {
    format!(
        "{}{}",
        assign("ARMADA_DEVICE_ID", "ayn-odin-2"),
        assign("ARMADA_DEVICE_NAME", "AYN Odin 2"),
    )
}

fn bottom_env() -> String {
    format!(
        "{}{}",
        assign("WAYLAND_DISPLAY", "gamescope-secondary"),
        assign("GAMESCOPE_WAYLAND_DISPLAY", "gamescope-secondary"),
    )
}

fn assign(key: &str, value: &str) -> String {
    format!("{key}={}\n", bash_q(value))
}

fn bash_q(value: &str) -> String {
    let output = Command::new("bash")
        .args(["-c", "printf %q \"$1\"", "bash", value])
        .output()
        .unwrap_or_else(|err| panic!("bash: {err}"));
    if !output.status.success() {
        panic!("bash printf exited {}", output.status);
    }
    String::from_utf8(output.stdout).unwrap_or_else(|_| panic!("bash printf was not utf-8"))
}

fn write_atomic(path: &Path, body: &str) -> Result<(), String> {
    write_bytes(path, body.as_bytes())
}

fn write_bytes(path: &Path, body: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    let tmp = path.with_extension("new");
    fs::write(&tmp, body).map_err(|err| err.to_string())?;
    fs::rename(&tmp, path).map_err(|err| err.to_string())
}

const HERO_PNG: &[u8] = include_bytes!("hero.png");
const LOGO_PNG: &[u8] = include_bytes!("logo.png");

fn wait_for_display(xvfb: &mut Child, display_path: &Path) -> Result<u32, String> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if let Some(status) = xvfb.try_wait().map_err(|err| err.to_string())? {
            return Err(format!("Xvfb exited before reporting a display: {status}"));
        }
        let text = fs::read_to_string(display_path).map_err(|err| err.to_string())?;
        if let Some(number) = text.strip_suffix('\n') {
            return number
                .parse()
                .map_err(|err| format!("invalid Xvfb display number {number:?}: {err}"));
        }
        thread::sleep(Duration::from_millis(50));
    }
    Err("Xvfb did not report a display within 5 seconds".to_string())
}

fn require_tools() -> Result<(), String> {
    for tool in ["bash", "Xvfb", "xdotool", "import", "convert"] {
        let status = Command::new("bash")
            .args(["-c", "command -v \"$1\" >/dev/null", "bash", tool])
            .status()
            .map_err(|err| err.to_string())?;
        if !status.success() {
            return Err(format!("missing {tool}"));
        }
    }
    Ok(())
}

fn cargo(args: &[&str]) -> Result<(), String> {
    let status = Command::new("cargo")
        .args(args)
        .current_dir(root()?)
        .status()
        .map_err(|err| err.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("cargo {} exited {status}", args.join(" ")))
    }
}

#[derive(Serialize, Deserialize)]
struct Instance {
    pid: u32,
    xvfb_pid: u32,
    display: String,
    runtime_dir: PathBuf,
    fixture: String,
}

fn read_stamp() -> Result<Option<Instance>, String> {
    let path = stamp_path()?;
    if !path.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(&path).map_err(|err| err.to_string())?;
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|err| err.to_string())
}

fn write_stamp(stamp: &Instance) -> Result<(), String> {
    let path = stamp_path()?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    let text = serde_json::to_string_pretty(stamp).map_err(|err| err.to_string())?;
    fs::write(path, text).map_err(|err| err.to_string())
}

fn stamp_path() -> Result<PathBuf, String> {
    Ok(root()?.join("target/verify-run/instance.json"))
}

fn root() -> Result<PathBuf, String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    path.canonicalize().map_err(|err| err.to_string())
}

fn proc_environ(pid: u32) -> Result<std::collections::HashMap<String, String>, String> {
    let bytes = fs::read(format!("/proc/{pid}/environ")).map_err(|err| err.to_string())?;
    let mut map = std::collections::HashMap::new();
    for entry in bytes.split(|byte| *byte == 0) {
        if entry.is_empty() {
            continue;
        }
        let entry = String::from_utf8_lossy(entry);
        if let Some((key, value)) = entry.split_once('=') {
            map.insert(key.to_string(), value.to_string());
        }
    }
    Ok(map)
}

fn pid_alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

fn kill_pid(pid: u32) {
    if !pid_alive(pid) {
        return;
    }
    let _ = Command::new("kill").arg(pid.to_string()).status();
    let start = Instant::now();
    while pid_alive(pid) && start.elapsed() < Duration::from_secs(2) {
        thread::sleep(Duration::from_millis(50));
    }
    if pid_alive(pid) {
        let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
    }
    reap(pid);
}

fn reap(pid: u32) {
    extern "C" {
        fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    }
    let mut status = 0;
    // SAFETY: `status` is a live i32, and `waitpid` only reaps `pid`. A pid that
    // is not our child returns -1 and does not write through any other pointer.
    unsafe {
        waitpid(pid as i32, &mut status, 0);
    }
}
