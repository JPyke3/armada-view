#!/usr/bin/env python3
"""Drive the native app-session UI on a private Wayland display, on a dev host.

Build armada-view separately. Requires a local systemd user manager, Sway, grim,
Dolphin and Konsole. Use --tools /path/to/extracted/usr for unpacked Sway/Grim.
The verifier refuses installed or running Armada bottom services; it does not
install a unit, restart one, change the manager environment, or use host input.
"""

import argparse
from array import array
from contextlib import ExitStack, suppress
import json
import os
from pathlib import Path
import shutil
import socket
import stat
import struct
import subprocess as sp
import sys
import tempfile
import time


SCRIPT = Path(__file__).resolve()
ROOT = SCRIPT.parent.parent
SERVICE = "armada-bottom-gamescope.service"
ALIAS = "gamescope-secondary"
WIDTH, HEIGHT = 1240, 1080
HOME_TITLE = "Armada View - No game"
APPS_TITLE = "Armada View - Apps"
OVERVIEW_TITLE = "Armada View - Overview"
DOLPHIN, KONSOLE, CONFIRM = "org.kde.dolphin", "org.kde.konsole", "test.armada.close"
HOME_BAR, OVERVIEW_BAR = (1000, 1028), (1160, 1028)
OVERVIEW_CLOSE, OVERVIEW_HOME = (1040, 144), (968, 1028)
DOCK_CROP = "1124,421 100x238"


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def wait(label, read, timeout=12):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        try:
            result = read()
        except (FileNotFoundError, ConnectionRefusedError):
            result = None
        if result:
            return result
        time.sleep(0.1)
    raise RuntimeError(f"Timed out: {label}")


def in_staging_unit(pid):
    return any(line.endswith("/" + SERVICE) for line in Path(f"/proc/{pid}/cgroup").read_text().splitlines())


def private_runtime():
    require(in_staging_unit(os.getpid()) and os.getuid() != 0, "Run the verifier on a dev host, without sudo")
    runtime = Path(os.environ["XDG_RUNTIME_DIR"])
    require(runtime.parent == Path("/tmp") and runtime.name.startswith("av-sess-")
            and runtime == runtime.resolve() and runtime.stat().st_uid == os.getuid()
            and stat.S_IMODE(runtime.stat().st_mode) == 0o700,
            "Staging requires a fresh private runtime")
    return runtime


def connect(path, expected_pid=None):
    """Connect to a socket inside the scratch runtime and verify its peer."""
    runtime = Path(os.environ["XDG_RUNTIME_DIR"])
    path = Path(path)
    require(path == path.resolve() and path.is_relative_to(runtime), f"Non-fixture socket: {path}")
    require(stat.S_ISSOCK(path.lstat().st_mode), f"Not a socket: {path}")
    sock = socket.socket(socket.AF_UNIX)
    try:
        sock.settimeout(3)
        sock.connect(str(path))
        pid, uid, _ = struct.unpack("=iII", sock.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))
        require(uid == os.getuid() and in_staging_unit(pid), f"Unexpected socket peer at {path}: {pid}")
        require(expected_pid is None or pid == expected_pid, f"Wrong compositor at {path}: {pid}")
        return sock, pid
    except BaseException:
        sock.close()
        raise


def exact(sock, length):
    data = bytearray()
    while len(data) < length:
        chunk = sock.recv(length - len(data))
        require(chunk, "Unexpected EOF from compositor")
        data.extend(chunk)
    return bytes(data)


class Wayland:
    """The registry and sync requests shared by the virtual pointer and close fixture."""

    def __init__(self, sock):
        self.sock = sock
        self.next_id = 3
        self.globals = {}
        self.send(1, 1, 2)  # wl_display.get_registry
        self.sync()

    def new_id(self):
        result = self.next_id
        self.next_id += 1
        return result

    def send(self, obj, opcode, *words, tail=b"", fd=None):
        payload = struct.pack(f"={len(words)}I", *words) + tail
        message = struct.pack("=II", obj, ((8 + len(payload)) << 16) | opcode) + payload
        if fd is None:
            self.sock.sendall(message)
        else:
            sent = self.sock.sendmsg([message], [(socket.SOL_SOCKET, socket.SCM_RIGHTS, array("i", [fd]))])
            self.sock.sendall(message[sent:])

    def event(self):
        obj, header = struct.unpack("=II", exact(self.sock, 8))
        opcode = header & 0xFFFF
        payload = exact(self.sock, (header >> 16) - 8)
        if obj == 1 and opcode == 0:
            raise RuntimeError(f"Wayland protocol error: {payload[12:].rstrip(bytes(1))!r}")
        if obj == 2 and opcode == 0:  # wl_registry.global
            name, length = struct.unpack_from("=II", payload)
            interface = payload[8:8 + length - 1].decode()
            self.globals[interface] = name
        return obj, opcode, payload

    def sync(self):
        callback = self.new_id()
        self.send(1, 0, callback)  # wl_display.sync
        while True:
            obj, opcode, _ = self.event()
            if (obj, opcode) == (callback, 0):
                return

    def bind(self, interface):
        require(interface in self.globals, f"Compositor does not advertise {interface}")
        obj = self.new_id()
        # wl_registry.bind(name, interface, version, id). Use only version 1 requests.
        self.send(2, 0, self.globals[interface], tail=wl_string(interface) + struct.pack("=II", 1, obj))
        return obj


def wl_string(value):
    value = value.encode() + bytes(1)
    return struct.pack("=I", len(value)) + value + bytes(-len(value) % 4)


class Pointer:
    def __init__(self, sock):
        self.wl = Wayland(sock)
        manager = self.wl.bind("zwlr_virtual_pointer_manager_v1")
        self.pointer = self.wl.new_id()
        self.wl.send(manager, 0, 0, self.pointer)  # create_virtual_pointer on default seat
        self.wl.sync()

    def frame(self, opcode, *args):
        stamp = (time.monotonic_ns() // 1_000_000) & 0xFFFFFFFF
        self.wl.send(self.pointer, opcode, stamp, *args)
        self.wl.send(self.pointer, 4)  # frame
        self.wl.sync()

    def move(self, x, y):
        self.frame(1, x, y, WIDTH, HEIGHT)  # motion_absolute

    def click(self, x, y):
        self.move(x, y)
        time.sleep(0.08)
        self.frame(2, 0x110, 1)  # BTN_LEFT pressed
        time.sleep(0.08)
        self.frame(2, 0x110, 0)
        # Leave the cursor on target until the UI processes the release.


def confirmation_fixture():
    """Keep the same xdg_toplevel mapped after close until the user clicks it."""
    runtime = private_runtime()
    with connect(os.environ["WAYLAND_DISPLAY"])[0] as sock, tempfile.TemporaryFile(dir=runtime) as pixels:
        wl = Wayland(sock)
        compositor, shm, wm, seat = map(wl.bind, ("wl_compositor", "wl_shm", "xdg_wm_base", "wl_seat"))
        pool, normal, pending, surface, shell, top, pointer = (wl.new_id() for _ in range(7))
        stride = WIDTH * 4
        size = stride * HEIGHT
        for color in (0x00236772, 0x00B76B21):  # XRGB8888: teal, then amber
            pixels.write(struct.pack("=I", color) * (WIDTH * HEIGHT))
        pixels.flush()
        wl.send(shm, 0, pool, size * 2, fd=pixels.fileno())  # wl_shm.create_pool
        for buf, offset in ((normal, 0), (pending, size)):
            wl.send(pool, 0, buf, offset, WIDTH, HEIGHT, stride, 1)
        wl.send(compositor, 0, surface)
        wl.send(wm, 2, shell, surface)  # get_xdg_surface
        wl.send(shell, 1, top)  # get_toplevel
        wl.send(top, 2, tail=wl_string("Click to confirm close after request"))
        wl.send(top, 3, tail=wl_string(CONFIRM))
        wl.send(seat, 0, pointer)
        wl.send(surface, 6)  # initial empty commit
        sock.settimeout(75)
        closing = False
        while True:
            obj, opcode, payload = wl.event()
            if (obj, opcode) == (wm, 0):  # ping/pong
                wl.send(wm, 3, *struct.unpack("=I", payload))
            elif (obj, opcode) == (shell, 0):  # configure/ack_configure
                wl.send(shell, 4, *struct.unpack("=I", payload))
            elif (obj, opcode) == (top, 1):  # xdg_toplevel.close
                closing = True
                (runtime / "fixture-close-requested").touch()
            elif closing and (obj, opcode) == (pointer, 3):
                _, _, button, pressed = struct.unpack("=IIII", payload)
                if button == 0x110 and not pressed:
                    (runtime / "fixture-close-confirmed").touch()
                    return
            else:
                continue
            if (obj, opcode) in ((shell, 0), (top, 1)):
                wl.send(surface, 1, pending if closing else normal, 0, 0)
                wl.send(surface, 2, 0, 0, WIDTH, HEIGHT)
                wl.send(surface, 6)


def ipc(path, kind, pid):
    with connect(path, pid)[0] as stream:
        stream.sendall(b"i3-ipc" + struct.pack("=II", 0, kind))
        header = exact(stream, 14)
        length, message_type = struct.unpack_from("=II", header, 6)
        require(header.startswith(b"i3-ipc") and message_type == kind and length <= 4_194_304, "Invalid Sway reply")
        return json.loads(exact(stream, length))


def windows(node):
    if node.get("pid"):
        yield node
    for child in node["nodes"] + node["floating_nodes"]:
        yield from windows(child)


def one_output(path, pid):
    active = [output for output in ipc(path, 3, pid) if output["active"]]
    if len(active) != 1:
        return None
    output = active[0]
    require(output["scale"] == 1 and (output["rect"]["width"], output["rect"]["height"]) == (WIDTH, HEIGHT),
            f"Unexpected output geometry: {output}")
    return output["name"]


def wayland_in(runtime):
    matches = [path for path in runtime.glob("wayland-*") if path.name[8:].isdigit() and path.is_socket()]
    require(len(matches) <= 1, f"More than one Wayland socket in {runtime}")
    return matches[0] if matches else None


class Panel:
    def __init__(self, wayland, sway, pid, pointer, evidence):
        self.sway, self.pid, self.pointer, self.evidence = sway, pid, pointer, evidence
        self.env = dict(os.environ, WAYLAND_DISPLAY=str(wayland), XDG_RUNTIME_DIR=str(wayland.parent))
        self.output = wait("one inner output", lambda: one_output(sway, pid))

    def tree(self):
        return ipc(self.sway, 4, self.pid)

    def find(self, *, title=None, app=None, window_id=None, focused=None):
        for node in windows(self.tree()):
            if ((title is None or node["name"] == title)
                and (app is None or node["app_id"] == app)
                and (window_id is None or node["id"] == window_id)
                and (focused is None or node["focused"] == focused)):
                return node
        return None

    def shell(self, title):
        wait(title, lambda: self.find(title=title, focused=True))
        # The title can change before Iced commits the corresponding frame.
        if title in (HOME_TITLE, OVERVIEW_TITLE):
            color = bytes.fromhex("171719" if title == OVERVIEW_TITLE else "0b0b0c")
            wait(f"painted {title}", lambda: self.crop("620,40 1x1") == color)
        else:
            time.sleep(0.45)  # finish the Apps sheet animation

    def app(self, name, window_id=None):
        def fullscreen():
            node = self.find(app=name, window_id=window_id, focused=True)
            if (node and node["fullscreen_mode"] == 1
                and node["rect"] == {"x": 0, "y": 0, "width": WIDTH, "height": HEIGHT}):
                return node
            return None
        window = wait(f"focused fullscreen {name} ({window_id=})", fullscreen, timeout=16)
        time.sleep(0.3)  # allow the app/navigation layer to paint before clicking it
        return window["id"]

    def capture(self, *args):
        return sp.check_output(["grim", *args], env=self.env, timeout=5)

    def crop(self, area):
        ppm = self.capture("-g", area, "-t", "ppm", "-")
        header, sep, pixels = ppm.partition(b"\n255\n")
        require(header.startswith(b"P6\n") and sep and pixels, "grim returned an invalid PPM")
        return pixels

    def shot(self, label):
        self.pointer.move(20, 60)
        time.sleep(0.35)  # allow Iced to dismiss tooltips before capture
        path = self.evidence / label
        png = self.capture("-o", self.output, "-")
        require(png[:8] == b"\x89PNG\r\n\x1a\n" and struct.unpack_from(">II", png, 16) == (WIDTH, HEIGHT),
                "grim did not capture the native bottom resolution")
        path.with_suffix(".png").write_bytes(png)
        path.with_suffix(".json").write_text(json.dumps(self.tree(), indent=2) + "\n")
        print(label, flush=True)

    def click(self, point):
        self.pointer.click(*point)

    def launcher(self, point):
        self.shell(HOME_TITLE)
        self.click((1178, 1015))
        self.shell(APPS_TITLE)
        self.click(point)


def walkthrough(panel, runtime):
    panel.shell(HOME_TITLE)
    empty_dock = panel.crop(DOCK_CROP)
    panel.launcher((190, 325))
    dolphin = panel.app(DOLPHIN)
    panel.shot("01-dolphin-fullscreen")
    panel.click(HOME_BAR)
    panel.shell(HOME_TITLE)
    def populated_dock():
        current = panel.crop(DOCK_CROP)
        return current if current != empty_dock else None

    dolphin_dock = wait("Dolphin in Home dock", populated_dock)
    panel.shot("02-home-dock")
    panel.click((1180, 540))
    panel.app(DOLPHIN, dolphin)
    panel.shot("03-dolphin-resumed")
    panel.click(HOME_BAR)
    panel.launcher((478, 325))
    konsole = panel.app(KONSOLE)
    panel.shot("04-konsole-fullscreen")
    panel.click(OVERVIEW_BAR)
    panel.shell(OVERVIEW_TITLE)
    panel.shot("05-overview-konsole")
    arrow_chip = bytes.fromhex("29292d")
    wait("Overview exposes a previous card", lambda: panel.crop("72,430 1x1") == arrow_chip)
    panel.click((72, 464))
    wait("Overview exposes a next card", lambda: panel.crop("1168,430 1x1") == arrow_chip)
    panel.shot("06-overview-dolphin")
    panel.click((620, 520))  # resume selected card
    panel.app(DOLPHIN, dolphin)
    panel.click(HOME_BAR)
    panel.shell(HOME_TITLE)
    panel.click((1180, 605))  # second dock entry
    panel.app(KONSOLE, konsole)
    panel.click(OVERVIEW_BAR)
    panel.shell(OVERVIEW_TITLE)
    panel.click(OVERVIEW_CLOSE)
    wait("Konsole closed", lambda: not panel.find(window_id=konsole))
    panel.shell(OVERVIEW_TITLE)
    panel.shot("07-konsole-closed")
    panel.click(OVERVIEW_HOME)
    panel.launcher((768, 325))
    confirmation = panel.app(CONFIRM)
    panel.click(OVERVIEW_BAR)
    panel.shell(OVERVIEW_TITLE)
    panel.click(OVERVIEW_CLOSE)
    wait("fixture received xdg_toplevel.close", (runtime / "fixture-close-requested").exists)
    panel.app(CONFIRM, confirmation)
    panel.shot("08-close-awaits-confirmation")
    panel.click(HOME_BAR)
    panel.shell(HOME_TITLE)
    require(panel.find(window_id=confirmation), "Close removed the live fixture window")
    panel.shot("09-dock-retains-unclosed-window")
    panel.click((1180, 605))
    panel.app(CONFIRM, confirmation)  # same window, not a relaunch
    panel.click((620, 540))
    wait("fixture accepted close", (runtime / "fixture-close-confirmed").exists)
    wait("confirmed window unmapped", lambda: not panel.find(window_id=confirmation))
    panel.shell(HOME_TITLE)
    wait("only Dolphin remains in the dock", lambda: panel.crop(DOCK_CROP) == dolphin_dock)
    panel.shot("10-dock-after-confirmation")
    panel.click((1180, 540))
    panel.app(DOLPHIN, dolphin)
    panel.click(HOME_BAR)
    panel.launcher((478, 325))
    relaunched = panel.app(KONSOLE)
    require(relaunched != konsole and panel.find(window_id=dolphin), "Close all requires two live windows")
    panel.click(OVERVIEW_BAR)
    panel.shell(OVERVIEW_TITLE)
    panel.shot("11-overview-before-close-all")
    panel.click((620, 892))  # Close all
    wait("Dolphin and Konsole closed", lambda: not panel.find(app=DOLPHIN) and not panel.find(app=KONSOLE))
    panel.shell(HOME_TITLE)
    wait("dock cleared", lambda: panel.crop(DOCK_CROP) == empty_dock)
    panel.shot("12-home-empty")


def start(stack, evidence, log, command, env):
    out = stack.enter_context((evidence / log).open("wb"))
    child = sp.Popen(command, env=env, stdin=sp.DEVNULL, stdout=out, stderr=sp.STDOUT)

    def stop():
        if child.poll() is None:
            child.terminate()
            try:
                child.wait(timeout=4)
            except sp.TimeoutExpired:
                child.kill()
                child.wait()

    stack.callback(stop)
    return child


def desktop_catalog(runtime):
    path = Path(os.environ["XDG_DATA_HOME"]) / "applications"
    path.mkdir(parents=True)
    programs = {
        DOLPHIN: ("Dolphin", "/usr/bin/dolphin " + str(Path.home()), "system-file-manager"),
        KONSOLE: ("Konsole", "/usr/bin/konsole --separate -e /usr/bin/bash --noprofile --norc", "utilities-terminal"),
        CONFIRM: ("Persistence fixture", f'{sys.executable} -B "{SCRIPT}" --close-fixture', "dialog-warning"),
    }
    for app_id, (name, command, icon) in programs.items():
        (path / f"{app_id}.desktop").write_text(
            f"[Desktop Entry]\nType=Application\nName={name}\nExec={command}\nIcon={icon}\nCategories=Utility;\n"
        )
    # Provide system MIME and icon data without adding system desktop entries.
    system_data = Path(os.environ["XDG_DATA_DIRS"])
    for name in ("icons", "mime"):
        if Path(f"/usr/share/{name}").is_dir():
            (system_data / name).symlink_to(f"/usr/share/{name}", target_is_directory=True)
    (runtime / "armada-view-feed").write_text("output=on\nsystem=awake\n")
    (runtime / "selection").write_text("appid=0\n")


def staged(runtime, evidence, binary):
    require(runtime == private_runtime(), "Runtime argument does not match XDG_RUNTIME_DIR")
    require(not any(key in os.environ for key in ("DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET", "SWAYSOCK")),
            "Staging inherited a display")
    desktop_catalog(runtime)
    config = runtime / "outer.conf"
    config.write_text("xwayland disable\ndefault_border none\noutput * mode --custom 1240x1080 scale 1\n")
    outer_ipc = runtime / "outer-ipc"
    with ExitStack() as stack:
        outer = start(stack, evidence, "outer.log", ["sway", "-c", str(config)],
                      dict(os.environ, SWAYSOCK=str(outer_ipc), WLR_BACKENDS="headless", WLR_HEADLESS_OUTPUTS="1"))
        wait("one headless output (see outer.log)", lambda: one_output(outer_ipc, outer.pid))
        bottom = wait("headless Wayland socket", lambda: wayland_in(runtime))
        with connect(bottom, outer.pid)[0]:
            pass
        (runtime / ALIAS).symlink_to(bottom.name)
        (runtime / "armada-bottom-env").write_text(f"WAYLAND_DISPLAY={ALIAS}\nGAMESCOPE_WAYLAND_DISPLAY={ALIAS}\n")
        armada_env = dict(os.environ, WAYLAND_DISPLAY=ALIAS)
        if armada_env.pop("VERIFY_TRACE_WAYLAND", None):
            armada_env["WAYLAND_DEBUG"] = "1"
        armada = start(stack, evidence, "armada.log", [str(binary)], armada_env)

        def nested():
            require(armada.poll() is None, f"Armada View exited {armada.returncode}; see armada.log")
            for path in runtime.glob("av-*/ipc"):
                wayland = wayland_in(path.parent)
                if wayland:
                    sock, peer = connect(path)
                    sock.close()
                    status = Path(f"/proc/{peer}/status").read_text().splitlines()
                    require(any(line.startswith("PPid:") and line.split()[1] == str(armada.pid) for line in status),
                            "Nested compositor is not a child of the test Armada process")
                    return wayland, path, peer
            return None

        wayland, sway, pid = wait("Armada's nested Sway (see armada.log)", nested)
        sock = stack.enter_context(connect(wayland, pid)[0])
        panel = Panel(wayland, sway, pid, Pointer(sock), evidence)
        try:
            walkthrough(panel, runtime)
        except Exception:
            with suppress(Exception):
                panel.shot("failure")
            raise
    print("App-session verification passed.", flush=True)


def stage(binary, tools, trace_wayland):
    require(os.getuid() != 0, "Do not run as root")
    binary = binary.resolve(strict=True)
    require(os.access(binary, os.X_OK), f"Not executable: {binary}")
    real_runtime = Path(f"/run/user/{os.getuid()}")
    manager_env = {"PATH": "/usr/bin:/bin", "XDG_RUNTIME_DIR": str(real_runtime), "LC_ALL": "C"}
    for mode in ("--user", "--system"):
        service = sp.run(["/usr/bin/systemctl", mode, "show", "--property=LoadState", "--value", SERVICE],
                         capture_output=True, text=True, env=manager_env, timeout=10)
        require(service.returncode == 0 and service.stdout.strip() == "not-found",
                f"Refusing to stage: {mode} {SERVICE} is not verified absent ({service.stdout}{service.stderr})")
    for production in (real_runtime / ALIAS, real_runtime / "armada-bottom-env", Path("/usr/libexec/armada/device-env")):
        require(not os.path.lexists(production), f"Refusing to stage on an Armada host: {production}")
    path = "/usr/bin:/bin"
    if tools:
        tools = tools.resolve(strict=True)
        path = f"{tools / 'bin'}:{path}"
    for tool in ("sway", "grim", "dolphin", "konsole", "dbus-run-session"):
        require(shutil.which(tool, path=path), f"{tool} is missing (use --tools for extracted Sway and grim)")
    evidence_base = ROOT / "target/verify-evidence"
    evidence_base.mkdir(parents=True, exist_ok=True)
    evidence = Path(tempfile.mkdtemp(prefix="app-sessions-", dir=evidence_base))
    print(f"Evidence: {evidence}", flush=True)
    with tempfile.TemporaryDirectory(prefix="av-sess-", dir="/tmp") as scratch:
        runtime = Path(scratch)
        dirs = {"HOME": "home", "XDG_CONFIG_HOME": "config", "XDG_DATA_HOME": "data",
                "XDG_DATA_DIRS": "system-data", "XDG_CONFIG_DIRS": "system-config",
                "XDG_CACHE_HOME": "cache", "XDG_STATE_HOME": "state", "TMPDIR": "tmp",
                "ARMADA_VIEW_STEAM_ROOT": "steam"}
        for dest in dirs.values():
            (runtime / dest).mkdir(mode=0o700)
        env = dict(
            {key: str(runtime / dest) for key, dest in dirs.items()},
            PATH=path, LANG="C.UTF-8", XDG_RUNTIME_DIR=scratch, XDG_SESSION_TYPE="wayland",
            XDG_CURRENT_DESKTOP="KDE", QT_QPA_PLATFORM="wayland", QT_STYLE_OVERRIDE="Fusion",
            WLR_RENDERER="pixman", ICED_BACKEND="tiny-skia", FLATPAK_SYSTEM_DIR=str(runtime / "flatpak"),
            ARMADA_VIEW_DEVICE_PROFILE=("ARMADA_DEVICE_ID=ayn-thor\nARMADA_DEVICE_NAME='AYN Thor'\n"
                                        "ARMADA_SECONDARY_CONNECTOR=DSI-1\n"
                                        "ARMADA_SECONDARY_TOUCHSCREEN=bottom_touchscreen\nARMADA_PANEL_ORIENTATION=right\n"),
            ARMADA_VIEW_SELECTION=str(runtime / "selection"), ARMADA_VIEW_AMBIENT_SECONDS="600",
            ARMADA_VIEW_CONTROL_SOCKET=str(runtime / "no-control.sock"),
        )
        if tools:
            env["LD_LIBRARY_PATH"] = str(tools / "lib64")
        if trace_wayland:
            env["VERIFY_TRACE_WAYLAND"] = "1"
        # StartTransientUnit rejects an existing unit even if it appears after the
        # LoadState check. No cleanup command addresses the unit by name.
        command = ["/usr/bin/systemd-run", "--user", "--wait", "--pipe", "--collect", "--quiet",
                   "--expand-environment=no", f"--unit={SERVICE}", "--property=Type=exec",
                   "--property=RuntimeMaxSec=180s",
                   "--property=KillMode=control-group", "--property=UMask=0077", "--",
                   "/usr/bin/env", "-i", *(f"{key}={value}" for key, value in env.items()),
                   sys.executable, "-B", str(SCRIPT), "--staged", scratch, str(evidence), str(binary)]
        return sp.call(command, env=manager_env, stdin=sp.DEVNULL)


def main():
    if sys.argv[1:] == ["--close-fixture"]:
        confirmation_fixture()
        return 0
    if len(sys.argv) == 5 and sys.argv[1] == "--staged":
        staged(*map(Path, sys.argv[2:]))
        return 0
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default=ROOT / "target/debug/armada-view", type=Path)
    parser.add_argument("--tools", type=Path, help="prefix with bin/sway, bin/grim and lib64; otherwise use system tools")
    parser.add_argument("--trace-wayland", action="store_true", help="record Wayland traffic in armada.log")
    args = parser.parse_args()
    return stage(args.binary, args.tools, args.trace_wayland)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, RuntimeError, sp.SubprocessError) as error:
        sys.exit(f"App-session verification failed: {error}")
