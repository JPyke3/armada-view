#!/usr/bin/env python3
"""Record the native Armada View UI on an isolated Xvfb display."""

import argparse
from contextlib import ExitStack
import math
import os
from pathlib import Path
import shutil
import signal
import subprocess as sp
import tempfile
import threading
import time


ROOT = Path(__file__).resolve().parent.parent
SIZE = "1240x1080"
APP_ID = 753640
GAME = "Outer Wilds"
DESKTOP_ENTRIES = (
    "org.kde.ark", "org.kde.dolphin", "org.kde.dragonplayer", "org.kde.elisa",
    "ai.storyteller.figcraft", "org.kde.filelight", "org.kde.gwenview", "org.kde.kcalc",
    "org.kde.kcharselect", "org.kde.kfind", "org.kde.kolourpaint", "org.kde.konsole",
    "org.kde.kwrite", "org.kde.okular", "org.kde.spectacle", "org.kde.plasma-systemmonitor",
)


def catalog(work, home):
    data = work / "data"
    dest = data / "applications"
    dest.mkdir(parents=True)
    (data / "icons").symlink_to("/usr/share/icons", target_is_directory=True)
    sources = (Path("/usr/share/applications"),
               Path("/var/lib/flatpak/exports/share/applications"),
               home / ".local/share/flatpak/exports/share/applications")
    for entry in DESKTOP_ENTRIES:
        name = f"{entry}.desktop"
        source = next((path / name for path in sources if (path / name).is_file()), None)
        if source:
            shutil.copyfile(source, dest / name)
    exported = home / ".local/share/flatpak/exports/share/icons"
    if exported.is_dir():
        fixture_icons = work / "home/.local/share/flatpak/exports/share/icons"
        fixture_icons.parent.mkdir(parents=True)
        fixture_icons.symlink_to(exported, target_is_directory=True)


def prepare(work, home):
    (work / "device").write_text("ARMADA_DEVICE_ID=ayn-thor\nARMADA_DEVICE_NAME=AYN\\ Thor\n"
                                 "ARMADA_SECONDARY_CONNECTOR=DSI-1\nARMADA_SECONDARY_TOUCHSCREEN=bottom_touchscreen\n"
                                 "ARMADA_PANEL_ORIENTATION=right\n")
    (work / "armada-bottom-env").write_text("WAYLAND_DISPLAY=gamescope-secondary\nGAMESCOPE_WAYLAND_DISPLAY=gamescope-secondary\n")
    (work / "armada-view-feed").write_text("output=on\nsystem=awake\n")
    (work / "home").mkdir()
    catalog(work, home)


def select(work, appid=None, name=None):
    pending = work / "selection.new"
    pending.write_text(f"appid={appid}\nname={name}\n" if appid else "appid=0\n")
    pending.replace(work / "selection")


def fill_log(work, stop):
    path = work / "mangohud" / str(APP_ID) / "trace.csv"
    path.parent.mkdir(parents=True)
    rows = ["fps,frametime,cpu_load,gpu_load,ram_used,cpu_mhz,gpu_core_clock,cpu_temp,gpu_temp,elapsed"]
    for step in range(61):
        spike = {13: 5, 24: 10, 41: 13, 53: 7}.get(step, 0)
        frame = 16.7 + math.sin(step * .31) * .8 + spike
        rows.append(f"{1000 / frame:.1f},{frame:.2f},{40 + step % 5},{78 + step % 11},5.8,2450,820,62,57,{step * 200_000_000}")
    while not stop.is_set():
        pending = path.with_suffix(".tmp")
        pending.write_text("\n".join(rows) + "\n")
        pending.replace(path)
        if stop.wait(.2):
            return
        step += 1
        frame = 16.7 + math.sin(step * .31) * .8
        rows.append(f"{1000 / frame:.1f},{frame:.2f},40,78,5.8,2450,820,62,57,{step * 200_000_000}")
        del rows[1]


def stop(process, sig=signal.SIGTERM):
    if process.poll() is None:
        process.send_signal(sig)
        try:
            process.wait(timeout=5)
        except sp.TimeoutExpired:
            process.kill()
            process.wait()


class Driver:
    def __init__(self, display, output, shell):
        self.display = display
        self.output = output
        self.shell = shell
        self.env = dict(os.environ, DISPLAY=display)

    def x(self, *args):
        if self.shell.poll() is not None:
            raise RuntimeError(f"Armada View exited with {self.shell.returncode}. See shell.log.")
        return sp.check_output(["xdotool", *map(str, args)], env=self.env, text=True).strip()

    def expect(self, title):
        pattern = "^Armada View - " + title + "$"
        for _ in range(50):
            try:
                window = self.x("search", "--onlyvisible", "--name", pattern).splitlines()[0]
                self.x("windowfocus", window)
                return
            except (sp.CalledProcessError, IndexError):
                time.sleep(.12)
        raise RuntimeError(f"No window titled 'Armada View - {title}'")

    def click(self, x, y):
        self.x("mousemove", x, y, "mousedown", 1, "sleep", .12, "mouseup", 1)
        time.sleep(.35)

    def drag(self, x1, y1, x2, y2):
        self.x("mousemove", x1, y1, "mousedown", 1)
        for i in range(1, 9):
            self.x("mousemove", round(x1 + (x2 - x1) * i / 8), round(y1 + (y2 - y1) * i / 8))
            time.sleep(.06)
        self.x("mouseup", 1)
        time.sleep(.4)

    def shot(self, name):
        self.x("mousemove", 680, 50)
        time.sleep(.75)
        window = self.x("search", "--onlyvisible", "--name", "^Armada View - ").splitlines()[0]
        sp.run(["import", "-window", window, "-strip", str(self.output / f"{name}.png")], env=self.env, check=True)
        self.x("getwindowname", window)
        print(name, flush=True)


def fan_editor(d):
    def graph(name):
        d.shot(name)
        return sp.check_output(["convert", str(d.output / f"{name}.png"), "-crop",
                                "1050x570+100+236", "-depth", "8", "gray:-"])

    def same_graph(first, second):
        return len(first) == len(second) == 1050 * 570 and all(
            abs(a - b) <= 1 for a, b in zip(first, second)
        )

    d.click(810, 515)
    original = graph("fan-curve")
    d.click(720, 997)
    d.shot("fan-exact")
    d.click(575, 311)
    d.click(1120, 311)
    d.click(184, 408)
    if same_graph(graph("fan-stepped"), original):
        raise RuntimeError("Changing exact values did not move the fan point")
    d.click(955, 992)
    d.shot("fan-draft")
    d.click(1040, 858)
    d.click(106, 994)
    d.click(810, 515)
    if not same_graph(graph("fan-reverted"), original):
        raise RuntimeError("Reopening a reverted fan curve did not restore the original graph")
    d.drag(757, 629, 769, 610)
    edited = graph("fan-edited")
    if same_graph(edited, original):
        raise RuntimeError("Dragging a fan point did not change the graph")
    d.click(955, 992)
    d.click(189, 858)
    d.click(106, 994)
    d.click(1178, 1015)
    d.expect(str(APP_ID))
    d.click(1178, 1015)
    d.expect("Apps")
    d.click(870, 998)
    d.expect("Settings")
    d.click(260, 530)
    time.sleep(.5)
    d.click(810, 515)
    if not same_graph(graph("fan-saved"), edited):
        raise RuntimeError("Reopening Settings did not restore the saved fan curve")
    d.click(106, 994)


def walkthrough(d, work, stack):
    d.expect(str(APP_ID))
    time.sleep(2)
    d.shot("game")
    d.click(1178, 1015)
    d.expect("Apps")
    d.shot("apps")
    d.click(1014, 177)
    d.shot("categories")
    d.click(1060, 392)
    d.shot("apps-filtered")
    d.click(180, 325)
    d.shot("launch-failed")
    d.click(1178, 1015)
    d.click(542, 998)
    d.expect("Performance")
    d.shot("performance-no-feed")
    feed = threading.Event()
    stack.callback(feed.set)
    threading.Thread(target=fill_log, args=(work, feed), daemon=True).start()
    time.sleep(.7)
    d.shot("performance-fps")
    for x, section in ((620, "pacing"), (854, "details"), (1090, "cores")):
        d.click(x, 100)
        d.shot(f"performance-{section}")
    d.drag(990, 520, 240, 520)
    d.shot("performance-system")
    d.click(148, 100)
    d.shot("performance-off")
    d.drag(630, 340, 630, 840)
    d.expect("Apps")
    d.click(870, 998)
    d.expect("Settings")
    d.shot("settings")
    for x, y, name in ((260, 320, "game-profiles"), (820, 320, "power-profiles"),
                       (260, 530, "cooling"), (820, 530, "input-and-lights"),
                       (820, 740, "system"), (260, 740, "displays")):
        d.click(x, y)
        d.shot(name)
        if name == "cooling":
            fan_editor(d)
        if name == "input-and-lights":
            d.click(825, 771)
            d.shot("stick-lighting")
            d.drag(712, 407, 903, 407)
            d.shot("stick-lighting-edited")
            d.click(106, 994)
        if name == "displays":
            d.click(1110, 694)
            d.shot("brightness-synced")
            d.click(1110, 589)
            time.sleep(.5)
            d.click(650, 255)
            d.shot("brightness-editor")
            d.drag(790, 320, 580, 320)
            d.shot("brightness-edited")
            d.drag(580, 320, 840, 320)
            d.shot("brightness-edited-again")
            d.click(1115, 195)
            d.click(650, 480)
            d.shot("bottom-display-info")
            d.click(106, 994)
            d.click(650, 371)
            d.shot("ambient-controls")
        else:
            d.click(106, 994)
    d.click(223, 476)
    d.expect(f"{APP_ID} \\(ambient\\)")
    time.sleep(1.6)
    d.shot("ambient")
    d.click(1178, 1015)
    d.expect(str(APP_ID))
    select(work)
    d.expect("No game")
    d.shot("no-game")
    writes = (d.output / "control-fixture.log").read_text()
    for method in ("set_rgb", "save_fan_curves", "set_bottom_screen_brightness"):
        if f"\n{method} " not in writes:
            raise RuntimeError(f"No {method} request reached the control fixture")
    if writes.count("\nset_bottom_screen_brightness ") < 2:
        raise RuntimeError("The brightness fixture did not receive repeated edits")
    if writes.count("\nsave_fan_curves ") != 1:
        raise RuntimeError("Expected one fan save across discard and save")
    for state in ("true", "false"):
        if f"set_bottom_screen_brightness_sync [{state}]" not in writes:
            raise RuntimeError(f"Missing brightness sync change to {state}")


def navigation_motion(d):
    time.sleep(.8)
    for x, y, title in ((1178, 1015, "Apps"), (542, 998, "Performance"),
                        (870, 998, "Settings"), (214, 998, "Apps"),
                        (870, 998, "Settings")):
        d.click(x, y)
        d.expect(title)
        if title == "Performance":
            d.drag(630, 340, 630, 840)
            d.expect("Apps")
        time.sleep(.4)
    d.click(260, 740)
    time.sleep(.5)
    d.click(650, 480)
    time.sleep(.5)
    for _ in range(2):
        d.click(106, 994)
        time.sleep(.5)
    d.click(1178, 1015)
    d.expect(str(APP_ID))
    time.sleep(.5)


def ambient_motion(d):
    d.click(1178, 1015)
    d.expect("Apps")
    d.click(870, 998)
    d.expect("Settings")
    d.click(260, 740)
    d.click(650, 371)
    time.sleep(.5)
    d.click(223, 476)
    d.expect(f"{APP_ID} \\(ambient\\)")
    time.sleep(2.0)
    d.click(1178, 1015)
    d.expect(str(APP_ID))
    d.expect(f"{APP_ID} \\(ambient\\)")
    time.sleep(2.0)
    d.click(1178, 1015)
    d.expect(str(APP_ID))
    time.sleep(.7)


def record(args, driver, name, rate, walkthrough):
    with (driver.output / f"{name}-ffmpeg.log").open("wb") as log:
        video = sp.Popen(["ffmpeg", "-nostdin", "-y", "-loglevel", "warning", "-f", "x11grab",
                          "-framerate", str(rate), "-video_size", SIZE, "-i", driver.display,
                          "-pix_fmt", "yuv420p", "-c:v", args.encoder, "-b:v", "4000k",
                          "-movflags", "+faststart", str(driver.output / f"{name}.mp4")], stderr=log)
        try:
            time.sleep(.4)
            if video.poll() is not None:
                raise RuntimeError(f"FFmpeg could not start recording. See {log.name}.")
            walkthrough(driver)
        finally:
            stop(video, signal.SIGINT)
        if video.returncode not in (0, 255):
            raise RuntimeError(f"FFmpeg stopped during recording. See {log.name}.")


def capture(args):
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    home = Path.home()
    steam = args.steam_root.resolve()
    if not (steam / f"appcache/librarycache/{APP_ID}/library_hero.jpg").is_file():
        raise SystemExit(f"Outer Wilds Steam hero not found under {steam}. Use --steam-root with a populated cache.")
    with tempfile.TemporaryDirectory(prefix="av-redesign-") as temp, ExitStack() as stack:
        work = Path(temp)
        prepare(work, home)
        select(work, APP_ID, GAME)
        display_log = stack.enter_context((output / "xvfb.log").open("wb"))
        xvfb = sp.Popen(["Xvfb", "-displayfd", "1", "-screen", "0", f"{SIZE}x24", "-nolisten", "tcp", "-noreset", "-ac"], stdout=sp.PIPE, stderr=display_log)
        stack.callback(stop, xvfb)
        number = xvfb.stdout.readline().decode().strip()
        if not number.isdecimal():
            raise RuntimeError("Xvfb did not start. See xvfb.log.")
        display = f":{number}"
        env = dict(os.environ, DISPLAY=display, HOME=str(work / "home"), XDG_RUNTIME_DIR=str(work),
                   XDG_CONFIG_HOME=str(work / "config"), XDG_DATA_HOME=str(work / "home/.local/share"),
                   XDG_DATA_DIRS=str(work / "data"), FLATPAK_SYSTEM_DIR=str(work / "flatpak"),
                   RUST_LOG="warn", ICED_BACKEND=args.backend, ARMADA_VIEW_RUNTIME_DIR=str(work),
                   ARMADA_VIEW_DEVICE_ENV=str(work / "device"), ARMADA_VIEW_SELECTION=str(work / "selection"),
                   ARMADA_VIEW_STEAM_ROOT=str(steam), ARMADA_VIEW_MANGOHUD_LOG_DIR=str(work / "mangohud"),
                   ARMADA_VIEW_CONTROL_SOCKET=str(work / "control.sock"))
        if args.animations:
            env["ARMADA_VIEW_AMBIENT_SECONDS"] = "5"
        for key in ("WAYLAND_DISPLAY", "WAYLAND_SOCKET", "XAUTHORITY", "DBUS_SESSION_BUS_ADDRESS"):
            env.pop(key, None)
        for _ in range(40):
            if sp.run(["xdotool", "getdisplaygeometry"], env=env, capture_output=True).returncode == 0:
                break
            time.sleep(.05)
        else:
            raise RuntimeError("Xvfb did not accept connections. See xvfb.log.")
        fixture_log = stack.enter_context((output / "control-fixture.log").open("wb"))
        fixture = sp.Popen(["python3", str(ROOT / "scripts/redesign-fixture.py"), str(work / "control.sock")], stdout=fixture_log, stderr=sp.STDOUT, env=env)
        stack.callback(stop, fixture)
        for _ in range(40):
            if (work / "control.sock").is_socket():
                break
            time.sleep(.05)
        else:
            raise RuntimeError("Control fixture did not start. See control-fixture.log.")
        shell_log = stack.enter_context((output / "shell.log").open("wb"))
        shell = sp.Popen([str(args.binary.resolve())], env=env, stdout=shell_log, stderr=sp.STDOUT)
        stack.callback(stop, shell)
        driver = Driver(display, output, shell)
        driver.expect(str(APP_ID))
        if args.animations:
            time.sleep(.4)
            record(args, driver, "controls-and-navigation", 60, navigation_motion)
            record(args, driver, "ambient-logo", 60, ambient_motion)
        else:
            record(args, driver, "walkthrough", 24, lambda d: walkthrough(d, work, stack))
        print(output, flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/debug/armada-view")
    parser.add_argument("--steam-root", type=Path, default=Path.home() / ".local/share/Steam")
    parser.add_argument("--output", type=Path, default=ROOT / "target/redesign-evidence")
    parser.add_argument("--backend", default="wgpu", choices=("wgpu", "tiny-skia"))
    parser.add_argument("--animations", action="store_true", help="Record the controls and ambient animations in separate clips")
    parser.add_argument("--encoder", default="libopenh264", help="MP4 video encoder (for example libx264)")
    capture(parser.parse_args())


if __name__ == "__main__":
    main()
