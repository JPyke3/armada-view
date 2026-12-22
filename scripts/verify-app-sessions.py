#!/usr/bin/env python3
"""Check the Armada Gamescope patches or smoke-test a private patched compositor.

The smoke test needs a locally built Gamescope, Xwayland, a working Vulkan
render device, and ffmpeg. It does not connect to a host display or service.
"""

import argparse
from array import array
from contextlib import contextmanager, suppress
from dataclasses import dataclass
import hashlib
import os
from pathlib import Path
import select
import shutil
import signal
import socket
import struct
import subprocess as sp
import sys
import tempfile
import time


ROOT = Path(__file__).resolve().parent.parent
PATCH_NAMES = (
    "0048-armada-app-session-control.patch",
    "0049-armada-app-session-strip.patch",
    "0050-keep-first-wayland-frame.patch",
    "0051-refresh-shared-memory-buffers.patch",
    "0052-report-the-active-frame-limit.patch",
)
BASE_PATHS = ("src", "protocol", "meson.build", "meson_options.txt")
# Terra's OGC pin 4246b87f49d6116d5f863131dcc401fc52840644 plus Armada
# 83ab7190 patches through 0047. Submodule contents are outside the fingerprint.
BASE_HASH = "362592f4c74f8fe48cda58fa82d6366b7b97aaa3ee54d1d4687c3a0362a1f306"
MANAGER = "armada_session_manager_v1"
WIDTH, HEIGHT = 1240, 1080
BAR_WIDTH, STRIP = 320, 104
CONTENT = HEIGHT - STRIP
TIMEOUT = 12


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def patch_check(source, patch_dir):
    with tempfile.TemporaryDirectory(prefix="armada-patch-check-", dir="/tmp") as tmp:
        scratch = Path(tmp)
        for name in BASE_PATHS:
            path = source / name
            if path.is_dir():
                shutil.copytree(path, scratch / name, ignore=shutil.ignore_patterns("*.orig", "*.rej", "reshade"))
            else:
                shutil.copyfile(path, scratch / name)
        digest = hashlib.sha256()
        for path in sorted((p for p in scratch.rglob("*") if p.is_file()), key=Path.as_posix):
            blob = hashlib.sha256(path.read_bytes()).hexdigest()
            digest.update(f"{blob}  {path.relative_to(scratch).as_posix()}\n".encode())
        actual = digest.hexdigest()
        require(actual == BASE_HASH, f"Wrong prepared Gamescope baseline: {source}\nExpected {BASE_HASH}\nGot      {actual}")
        print(f"Prepared Gamescope baseline: {source} ({actual})", flush=True)
        # Run outside the checkout, even if invoked from a Git hook or worktree.
        env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        for name in PATCH_NAMES:
            command = ["git", "apply", "--whitespace=nowarn"]
            patch = patch_dir / name
            sp.run([*command, "--check", str(patch)], cwd=scratch, env=env, check=True)
            sp.run([*command, str(patch)], cwd=scratch, env=env, check=True)
            print(f"Applied {patch.name} in order to the scratch tree.", flush=True)


def wl_string(value):
    data = value.encode() + b"\0"
    return struct.pack("=I", len(data)) + data + bytes(-len(data) % 4)


def read_string(payload, offset=0):
    length, = struct.unpack_from("=I", payload, offset)
    start = offset + 4
    require(length > 0 and payload[start + length - 1:start + length] == b"\0", "Invalid Wayland string")
    return payload[start:start + length - 1].decode(), start + (length + 3) // 4 * 4


class Wayland:
    def __init__(self, stream):
        self.stream = stream
        self.ids = iter(range(3, 0xFF000000))
        self.globals = {}
        self.handlers = {2: self.registry}
        self.send(1, 1, 2)  # wl_display.get_registry
        self.sync()

    def registry(self, opcode, payload):
        if opcode == 0:
            name, = struct.unpack_from("=I", payload)
            interface, end = read_string(payload, 4)
            version, = struct.unpack_from("=I", payload, end)
            self.globals[interface] = (name, version)

    def send(self, obj, opcode, *words, tail=b"", fd=None):
        payload = struct.pack(f"={len(words)}I", *words) + tail
        message = struct.pack("=II", obj, ((8 + len(payload)) << 16) | opcode) + payload
        if fd is not None:
            sent = self.stream.sendmsg([message], [(socket.SOL_SOCKET, socket.SCM_RIGHTS, array("i", [fd]))])
            message = message[sent:]
        self.stream.sendall(message)

    def exact(self, length, deadline):
        data = bytearray()
        while len(data) < length:
            self.stream.settimeout(max(0.001, deadline - time.monotonic()))
            chunk = self.stream.recv(length - len(data))
            require(chunk, "Unexpected EOF from Gamescope")
            data.extend(chunk)
        return bytes(data)

    def until(self, label, ready):
        deadline = time.monotonic() + TIMEOUT
        while not ready():
            try:
                if time.monotonic() >= deadline:
                    raise TimeoutError
                obj, header = struct.unpack("=II", self.exact(8, deadline))
                size, opcode = header >> 16, header & 0xFFFF
                require(size >= 8 and size % 4 == 0, "Invalid Wayland message length")
                payload = self.exact(size - 8, deadline)
            except TimeoutError:
                raise RuntimeError(f"Timed out waiting for {label}") from None
            if (obj, opcode) == (1, 0):
                raise RuntimeError(f"Wayland protocol error: {read_string(payload, 8)[0]}")
            if obj in self.handlers:
                self.handlers[obj](opcode, payload)
        self.stream.settimeout(TIMEOUT)

    def sync(self):
        callback = next(self.ids)
        self.handlers[callback] = lambda *_: self.handlers.pop(callback)
        self.send(1, 0, callback)  # wl_display.sync
        self.until("wl_display.sync", lambda: callback not in self.handlers)

    def bind(self, interface, version=1):
        name, actual = self.globals.get(interface, (None, 0))
        require(actual >= version, f"Gamescope does not advertise {interface} v{version}")
        obj = next(self.ids)
        self.send(2, 0, name, tail=wl_string(interface) + struct.pack("=II", version, obj))
        return obj


def app_row(y):
    if y == 0 or y == CONTENT - 1:
        return b"\xff\x00\xff" * WIDTH  # first and last app rows
    left, right = (b"\xff\x00\x00", b"\x00\x00\xff") if y // 41 % 2 else (b"\x00\x00\xff", b"\xff\xff\x00")
    return left * 411 + right * (WIDTH - 411)


WHITE = b"\xff\xff\xff"
GREEN = b"\x00\xff\x00"
APP_PIXELS = b"".join(app_row(y) for y in range(CONTENT))


class Surfaces:
    def __init__(self, wl):
        self.wl = wl
        self.compositor = wl.bind("wl_compositor")
        self.shm = wl.bind("wl_shm")
        self.wm = wl.bind("xdg_wm_base")
        wl.handlers[self.wm] = self.wm_event

    def wm_event(self, opcode, payload):
        if opcode == 0:  # xdg_wm_base.ping
            self.wl.send(self.wm, 3, tail=payload)

    def create(self):
        surface = next(self.wl.ids)
        self.wl.send(self.compositor, 0, surface)
        return surface

    def buffer(self, storage, width, height):
        pool, buffer = next(self.wl.ids), next(self.wl.ids)
        self.wl.send(self.shm, 0, pool, width * height * 4, fd=storage.fileno())
        self.wl.send(pool, 0, buffer, 0, width, height, width * 4, 1)  # XRGB8888
        self.wl.send(pool, 1)  # destroy pool; buffer retains storage
        return buffer

    def paint(self, surface, width, height, rgb):
        require(len(rgb) == width * height * 3, "Invalid fixture pixel length")
        stride = width * 4
        size = stride * height
        pixels = bytearray(size)
        byteorder = (2, 1, 0) if sys.byteorder == "little" else (1, 2, 3)
        for channel, offset in enumerate(byteorder):
            pixels[offset::4] = rgb[channel::3]
        with tempfile.TemporaryFile() as storage:
            storage.write(pixels)
            storage.flush()
            buffer = self.buffer(storage, width, height)
        self.attach(surface, buffer, width, height)
        self.wl.handlers[buffer] = lambda *_: self.release_buffer(buffer)

    def attach(self, surface, buffer, width, height):
        self.wl.send(surface, 1, buffer, 0, 0)
        self.wl.send(surface, 2, 0, 0, width, height)
        self.wl.send(surface, 6)

    def release_buffer(self, buffer):
        self.wl.send(buffer, 0)  # wl_buffer.destroy after release
        del self.wl.handlers[buffer]


class Toplevel:
    def __init__(self, surfaces, name):
        self.wl, self.surfaces = surfaces.wl, surfaces
        self.name, self.app_id = f"Armada smoke {name}", f"test.armada.{name}"
        self.surface = surfaces.create()
        self.xdg, self.top = next(self.wl.ids), next(self.wl.ids)
        self.requested = (0, 0)
        self.configured = None
        self.is_app = name == "app"
        self.close_count = 0
        self.wl.handlers[self.xdg] = self.ack_configure
        self.wl.handlers[self.top] = self.toplevel_event
        self.wl.send(surfaces.wm, 2, self.xdg, self.surface)  # get_xdg_surface
        self.wl.send(self.xdg, 1, self.top)  # get_toplevel
        self.wl.send(self.top, 2, tail=wl_string(self.name))
        self.wl.send(self.top, 3, tail=wl_string(self.app_id))
        self.wl.send(self.surface, 6)  # initial empty commit

    def toplevel_event(self, opcode, payload):
        if opcode == 0:
            self.requested = struct.unpack_from("=ii", payload)
        elif opcode == 1:
            self.close_count += 1  # Ignore until the driver confirms close.

    def ack_configure(self, opcode, payload):
        if opcode != 0:
            return
        previous = self.configured
        self.configured = self.requested
        self.wl.send(self.xdg, 4, tail=payload)
        if previous == self.configured:
            return
        width, height = self.configured
        width, height = width or WIDTH, height or HEIGHT
        require(0 < width <= WIDTH and 0 < height <= HEIGHT, f"Invalid {self.name} size: {width}x{height}")
        pixels = APP_PIXELS if self.is_app and (width, height) == (WIDTH, CONTENT) else WHITE * (width * height)
        self.surfaces.paint(self.surface, width, height, pixels)

    def unmap(self):
        self.wl.send(self.surface, 1, 0, 0, 0)
        self.wl.send(self.surface, 6)


class Bar:
    def __init__(self, surfaces, layer_shell):
        self.wl, self.surfaces = surfaces.wl, surfaces
        self.surface = surfaces.create()
        self.layer = next(self.wl.ids)
        self.configured = None
        self.wl.handlers[self.layer] = self.event
        self.wl.send(layer_shell, 0, self.layer, self.surface, 0, 3, tail=wl_string("armada-session-bar"))
        self.wl.send(self.layer, 0, BAR_WIDTH, STRIP)  # set_size
        self.wl.send(self.layer, 1, 2 | 8)  # bottom | right
        self.wl.send(self.layer, 2, 0xFFFFFFFF)  # exclusive zone -1
        self.wl.send(self.surface, 6)
        self.wl.until("bar configure", lambda: self.configured is not None)

    def event(self, opcode, payload):
        require(opcode == 0, "Gamescope closed the controls bar")
        serial, width, height = struct.unpack("=III", payload)
        self.wl.send(self.layer, 6, serial)
        self.configured = (width, height)
        require(self.configured == (BAR_WIDTH, STRIP), f"Wrong controls bar configure: {self.configured}")
        self.surfaces.paint(self.surface, BAR_WIDTH, STRIP, GREEN * (BAR_WIDTH * STRIP))

    def destroy(self):
        self.wl.send(self.layer, 7)
        self.wl.send(self.surface, 0)


@dataclass(frozen=True)
class Window:
    id: int
    pid: int
    flags: int
    app_id: str
    title: str


class Session:
    def __init__(self, wl):
        self.wl = wl
        self.manager = wl.bind(MANAGER)
        self.done = False
        self.windows = {}
        wl.handlers[self.manager] = self.event

    def event(self, opcode, payload):
        if opcode == 0:
            id_, pid, flags = struct.unpack_from("=III", payload)
            app_id, offset = read_string(payload, 12)
            title, _ = read_string(payload, offset)
            require(id_ != 0 and id_ not in self.windows, f"Bad or duplicate window ID: {id_}")
            self.windows[id_] = Window(id_, pid, flags, app_id, title)
        elif opcode == 1:
            self.done = True

    def snapshot(self):
        self.done = False
        self.windows = {}
        self.wl.send(self.manager, 1)  # list
        self.wl.until("session window list", lambda: self.done)
        return self.windows

    def wait_for(self, label, predicate):
        deadline = time.monotonic() + TIMEOUT
        while time.monotonic() < deadline:
            windows = self.snapshot()
            if predicate(windows):
                return windows
            time.sleep(0.05)
        raise RuntimeError(f"Timed out waiting for {label}; last window list: {self.windows}")

    def window(self, top):
        windows = self.wait_for(top.name, lambda rows: any(w.app_id == top.app_id for w in rows.values()))
        matches = [w for w in windows.values() if w.app_id == top.app_id]
        require(len(matches) == 1, f"Multiple windows listed for {top.app_id}: {matches}")
        window = matches[0]
        require(window.pid == os.getpid() and window.title == top.name and not window.flags & 2,
                f"Wrong window metadata: {window}")
        return window.id

    def present(self, id_, top, inset):
        self.wl.send(self.manager, 2, id_, inset)
        expected = (WIDTH, HEIGHT - inset)
        try:
            self.wait_for(f"{top.name} focused with xdg_toplevel extent {expected}",
                          lambda rows: id_ in rows and rows[id_].flags & 1 and top.configured == expected)
        except RuntimeError as error:
            raise RuntimeError(f"{error}; last xdg_toplevel configure: {top.configured}") from None
        print(f"{top.name}: focused; xdg_toplevel configure {expected}; inset {inset}", flush=True)


# Permit screenshot color rounding near 0 and 255, but not mixed/blurred pixels.
SNAP_COLORS = bytes(0 if value <= 24 else 255 if value >= 231 else 127 for value in range(256))


def check_frame(wl, screenshot, evidence, label, expected):
    taken = None

    def event(opcode, payload):
        nonlocal taken
        if opcode == 2:  # gamescope_control.screenshot_taken
            taken, _ = read_string(payload)

    wl.handlers[screenshot] = event
    for attempt in range(1, 7):
        path = evidence / f"{label}-{attempt}.png"
        wl.send(screenshot, 2, tail=wl_string(str(path)) + struct.pack("=II", 3, 0))  # full_composition
        wl.until(f"Gamescope screenshot {path.name}", lambda: taken == str(path))
        with path.open("rb") as image:
            header = image.read(24)
        require(header[:8] == b"\x89PNG\r\n\x1a\n" and struct.unpack_from(">II", header, 16) == (WIDTH, HEIGHT),
                f"Wrong screenshot dimensions: {path}")
        rgb = sp.check_output(["ffmpeg", "-v", "error", "-i", str(path), "-frames:v", "1",
                               "-f", "rawvideo", "-pix_fmt", "rgb24", "-threads", "1", "-"], timeout=TIMEOUT)
        require(len(rgb) == len(expected), f"Wrong decoded screenshot length: {path}")
        if rgb.translate(SNAP_COLORS) == expected:
            print(f"Verified frame: {path.name}", flush=True)
            return
        time.sleep(0.15)  # Wayland configure/focus can precede presentation by a frame.
    mismatch = next(i for i, value in enumerate(rgb.translate(SNAP_COLORS)) if value != expected[i]) // 3
    pixel = slice(mismatch * 3, mismatch * 3 + 3)
    raise RuntimeError(f"Unexpected pixel at ({mismatch % WIDTH}, {mismatch // WIDTH}) in {path}: "
                       f"got #{rgb[pixel].hex()}, expected #{expected[pixel].hex()}")


@contextmanager
def private_gamescope(gamescope, evidence, opted_in):
    mode = "opted-in" if opted_in else "opted-out"
    log = evidence / f"gamescope-{mode}.log"
    with tempfile.TemporaryDirectory(prefix="armada-gs-", dir="/tmp") as tmp, log.open("wb") as out:
        base = Path(tmp)
        runtime, home = base / "run", base / "home"
        runtime.mkdir(mode=0o700)
        home.mkdir(mode=0o700)
        env = {key: os.environ[key] for key in ("PATH", "LD_LIBRARY_PATH", "VK_DRIVER_FILES", "VK_ICD_FILENAMES")
               if key in os.environ}
        env.update(HOME=str(home), XDG_RUNTIME_DIR=str(runtime))
        if opted_in:
            env["ARMADA_GAMESCOPE_APP_SESSIONS"] = "1"
        read, write = os.pipe()
        with os.fdopen(read, "rb") as ready:
            try:
                child = sp.Popen([str(gamescope), "--backend", "headless", "--expose-wayland",
                                  "-W", str(WIDTH), "-H", str(HEIGHT), "--hide-cursor-delay", "0",
                                  "--ready-fd", f"/proc/self/fd/{write}"],
                                 env=env, cwd=home, pass_fds=(write,), start_new_session=True,
                                 stdin=sp.DEVNULL, stdout=out, stderr=sp.STDOUT)
            finally:
                os.close(write)
            try:
                require(select.select([ready], [], [], TIMEOUT)[0], f"Gamescope {mode} not ready; see {log}")
                fields = os.read(ready.fileno(), 256).decode().split()
                require(len(fields) == 2, f"Gamescope {mode} did not start; see {log}")
                _, display = fields
                path = runtime / display
                require(path.parent == runtime and display.startswith("gamescope-") and not path.is_symlink()
                        and path.is_socket(), f"Unexpected Gamescope socket: {path}")
                with socket.socket(socket.AF_UNIX) as stream:
                    stream.settimeout(TIMEOUT)
                    stream.connect(str(path))
                    pid, uid, _ = struct.unpack("=iII", stream.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))
                    require((pid, uid) == (child.pid, os.getuid()), f"Unexpected peer at {path}: {pid}/{uid}")
                    yield Wayland(stream)
            finally:
                with suppress(ProcessLookupError):
                    os.killpg(child.pid, signal.SIGTERM)
                try:
                    child.wait(timeout=4)
                except sp.TimeoutExpired:
                    with suppress(ProcessLookupError):
                        os.killpg(child.pid, signal.SIGKILL)
                    child.wait()


def smoke(gamescope, evidence_base, switches):
    require(os.getuid() != 0, "Run without sudo")
    require(switches > 0, "Expected at least one switch")
    gamescope = gamescope.resolve(strict=True)
    require(gamescope.is_file() and os.access(gamescope, os.X_OK), f"Not executable: {gamescope}")
    require(shutil.which("ffmpeg"), "ffmpeg is required to decode Gamescope screenshots")
    evidence_base.mkdir(parents=True, exist_ok=True)
    evidence = Path(tempfile.mkdtemp(prefix="gamescope-app-sessions-", dir=evidence_base.resolve()))
    print(f"Evidence: {evidence}", flush=True)
    with private_gamescope(gamescope, evidence, opted_in=False) as wl:
        require("xdg_wm_base" in wl.globals, "Opted-out Gamescope does not expose XDG clients")
        require(MANAGER not in wl.globals, "Session control is exposed without the opt-in")
        print("Opted-out Gamescope does not advertise the session manager.", flush=True)

    with private_gamescope(gamescope, evidence, opted_in=True) as wl:
        require(wl.globals.get(MANAGER, (None, 0))[1] == 1, "Expected the opt-in session manager at v1")
        session = Session(wl)
        surfaces = Surfaces(wl)
        layer_shell = wl.bind("zwlr_layer_shell_v1")
        screenshot = wl.bind("gamescope_control", 3)
        shell, app = Toplevel(surfaces, "shell"), Toplevel(surfaces, "app")
        shell_id, app_id = session.window(shell), session.window(app)
        strip = (bytes((WIDTH - BAR_WIDTH) * 3) + GREEN * BAR_WIDTH) * STRIP
        app_frame = APP_PIXELS + strip

        session.present(app_id, app, STRIP)
        bar = Bar(surfaces, layer_shell)
        check_frame(wl, screenshot, evidence, "01-app", app_frame)

        with tempfile.TemporaryFile() as storage:
            size = WIDTH * CONTENT
            storage.truncate(size * 4)
            buffer = surfaces.buffer(storage, WIDTH, CONTENT)
            wl.handlers[buffer] = lambda *_: wl.handlers.pop(buffer)
            surfaces.attach(app.surface, buffer, WIDTH, CONTENT)
            check_frame(wl, screenshot, evidence, "01-blank", bytes(size * 3) + strip)
            surfaces.paint(app.surface, WIDTH, CONTENT, APP_PIXELS)
            wl.until("wl_buffer.release", lambda: buffer not in wl.handlers)
            storage.write(b"\xff" * (size * 4))
            storage.flush()
            surfaces.attach(app.surface, buffer, WIDTH, CONTENT)
            check_frame(wl, screenshot, evidence, "01-repaint", WHITE * size + strip)
            wl.send(buffer, 0)
            surfaces.paint(app.surface, WIDTH, CONTENT, APP_PIXELS)

        for switch in range(switches):
            suffix = f"-{switch + 1}" if switch else ""
            bar.destroy()
            session.present(shell_id, shell, 0)
            check_frame(wl, screenshot, evidence, "02-shell" + suffix, WHITE * (WIDTH * HEIGHT))
            session.present(app_id, app, STRIP)
            bar = Bar(surfaces, layer_shell)
            check_frame(wl, screenshot, evidence, "03-resumed-app" + suffix, app_frame)

        wl.send(session.manager, 3, app_id)  # close
        wl.until("app xdg_toplevel.close", lambda: app.close_count > 0)
        still_mapped = session.snapshot()
        require(app_id in still_mapped and shell_id in still_mapped and shell.close_count == 0 and app.close_count == 1,
                f"Close did not leave both windows mapped with only the app notified: {still_mapped}")
        check_frame(wl, screenshot, evidence, "04-awaiting-close-confirmation", app_frame)
        app.unmap()
        session.wait_for("app to unmap after accepting close", lambda rows: app_id not in rows and shell_id in rows)
        wl.send(session.manager, 0)  # destroy
        wl.sync()
    print("Private Gamescope app-session smoke passed.", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    check = commands.add_parser("patch-check", help="check the patches against the exact prepared Gamescope source")
    check.add_argument("--source", type=Path, required=True,
                       help="OGC 4246b87f Gamescope tree with Armada 83ab7190 patches through 0047")
    check.add_argument("--patch-dir", type=Path, required=True,
                       help="Armada checkout's packages/gamescope/patches directory")
    run = commands.add_parser("smoke", help="run the native Wayland protocol and pixel checks")
    run.add_argument("--gamescope", type=Path, required=True, help="Patched Gamescope executable")
    run.add_argument("--switches", type=int, default=1, help="How often to leave and resume the app")
    run.add_argument("--evidence-dir", type=Path, default=ROOT / "target/verify-evidence")
    args = parser.parse_args()
    if args.command == "patch-check":
        patch_check(args.source.resolve(strict=True), args.patch_dir.resolve(strict=True))
    else:
        smoke(args.gamescope, args.evidence_dir, args.switches)


if __name__ == "__main__":
    try:
        main()
    except (OSError, RuntimeError, sp.SubprocessError) as error:
        sys.exit(f"App-session verification failed: {error}")
