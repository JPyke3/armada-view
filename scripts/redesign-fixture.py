#!/usr/bin/env python3
"""Isolated Armada Control fixture for recording the native window. No system writes."""

import argparse
import copy
import json
import os
import socketserver
from pathlib import Path


def choices(**items):
    return [{"data": key.replace("_", "-"), "label": label} for key, label in items.items()]


curves = {
    "quiet": {"label": "Quiet", "curve": "0:0,55:0,65:64,80:166,99:255"},
    "moderate": {"label": "Moderate", "curve": "0:51,55:51,72:76,78:102,84:153,90:204,96:255"},
    "aggressive": {"label": "Aggressive", "curve": "0:51,50:102,65:153,75:204,90:255"},
}
profiles = {
    profile: {"label": profile.title(), "fan_curve": curve, "cpu_governor": "schedutil",
              "cpu_underclock": "none", "cpu_max": "", "cpu_max_policy0": None,
              "gpu_min": "", "gpu_max": "", "gpu_min_mhz": 200, "gpu_max_mhz": 900}
    for profile, curve in (("eco", "quiet"), ("balanced", "moderate"), ("performance", "aggressive"))
}
response = {"ramp_up": 36, "ramp_down": 6, "smoothing": 0.50, "min_pwm": 0}
fans = {"fanCurves": copy.deepcopy(curves), "factoryFanCurves": curves, "fanSettings": response.copy(),
        "factoryFanSettings": response, "profiles": profiles, "activeProfile": "balanced", "currentTemp": 62}

power = {"general": {"default_profile": "balanced"}, "profiles": profiles,
         "fan_curves": curves, "fan": {"charging_pwm": "51"}, "underclocks": {}}
config = {"power": copy.deepcopy(power), "powerDefaults": power, "cpuDeviceClass": "sm8550",
          "freqLimits": {"gpuMhz": [200, 320, 430, 550, 680, 800, 900, 1000], "gpuStockMaxMhz": 900,
                         "cpuPolicies": [{"id": 0, "cpus": "0-2", "khz": [614400, 844800, 1804800, 2265600],
                                          "mhz": [614.4, 844.8, 1804.8, 2265.6]}],
                         "cpuTopology": {"little": "0-2", "big": "3-6", "prime": "7"}},
          "perf": {"governors": ["schedutil", "performance", "powersave"], "schedulers": ["scx_lavd"],
                   "cpuCount": 8, "corePresets": choices(all="All cores", little="Little cores", big="Big cores", prime="Prime core")},
          "tweaks": {"global": {}, "games": {}}, "fexProfiles": {"fast": {"label": "Fast"}, "compatible": {"label": "Compatible"}},
          "turnipDrivers": [{"id": "stable", "label": "Stable", "version": "1"}, {"id": "experimental", "label": "Experimental", "version": "2"}],
          "envPresets": [{"name": "DXVK_FRAME_RATE", "description": "Maximum frame rate", "example": "60"}],
          "rgbSupported": True, "protonDefaults": [], "osVersion": "Armada OS · fixture", "ablVersion": "AYN Thor · fixture",
          "bottomScreenSupported": True, "bottomScreenEnabled": True, "bottomScreenBrightnessSupported": True,
          "bottomScreenActive": True, "bottomScreenBrightness": 65, "chargingFanPwm": 51,
          "sshEnabled": False, "swipeGesturesEnabled": True, "gyro": {"supported": True, "enabled": True, "orientation": "default"},
          "mtpEnabled": False, "desktopMode": "desktop", "desktopModes": choices(desktop="Plasma Desktop", mobile="Plasma Mobile"),
          "sleepMode": "s2idle", "sleepModes": choices(s2idle="Native sleep", fake="Fake sleep"),
          "controllerType": "deck-uhid", "controllerTypes": choices(deck_uhid="Steam Deck", xbox_series="Xbox Series", xb360="Xbox 360", ds5="DualSense")}

rgb = {"version": 1, "enabled": True, "linkBrightness": False, "color": "0080ff",
       "saturation": 85, "maxBrightness": 100, "brightness": 60}


def act(method, args):
    if method == "get_config":
        return config
    if method == "get_installed_games":
        return [{"appid": "753640", "name": "Outer Wilds"}, {"appid": "620", "name": "Portal 2"}]
    if method == "get_rgb":
        return rgb
    if method == "set_rgb":
        rgb.update(zip(("enabled", "linkBrightness", "color", "saturation", "maxBrightness", "brightness"), args))
        return rgb
    if method == "get_fans_state":
        return fans
    if method == "save_fan_curves":
        fans["fanCurves"], fans["fanSettings"] = args
        return fans
    if method == "get_current_temp":
        return fans["currentTemp"]
    if method == "save_power_config":
        config["power"] = args[0]
        return config
    if method == "save_tweaks":
        config["tweaks"] = args[0]
        return config
    if method == "get_panel_calibration":
        return {"supported": False}
    if method == "get_controller_state":
        return {"supported": False, "reason": "No controller in fixture", "controls": {}}
    if method == "get_sleep_logs_enabled":
        return config.setdefault("sleepLogsEnabled", False)
    if method == "get_bottom_screen_active":
        return config["bottomScreenActive"]
    if method == "reapply_perf":
        return {"pids": 1}
    field = {
        "set_bottom_screen_brightness": "bottomScreenBrightness", "set_bottom_screen_enabled": "bottomScreenEnabled",
        "set_controller_type": "controllerType", "set_swipe_gestures_enabled": "swipeGesturesEnabled",
        "set_charging_fan_pwm": "chargingFanPwm", "set_desktop_mode": "desktopMode", "set_sleep_mode": "sleepMode",
        "set_ssh_enabled": "sshEnabled", "set_mtp_enabled": "mtpEnabled", "set_sleep_logs_enabled": "sleepLogsEnabled",
    }.get(method)
    if field:
        config[field] = args[0]
        return args[0]
    if method in ("set_gyro_enabled", "set_gyro_orientation"):
        config["gyro"][method.removeprefix("set_gyro_")] = args[0]
        return args[0]
    raise ValueError(f"Fixture has no {method} action")


class Handler(socketserver.StreamRequestHandler):
    def handle(self):
        self.request.settimeout(4)
        try:
            message = json.loads(self.rfile.readline(1 << 20))
            method, args = message["method"], message["args"]
            if Path(f"{self.server.server_address}.locked").exists():
                reply = {"ok": False, "error": "Steam is locked", "code": "locked"}
            else:
                result = act(method, args)
                print(method, json.dumps(args, separators=(",", ":")), flush=True)
                reply = {"ok": True, "result": result}
        except (OSError, ValueError, KeyError, TypeError, IndexError) as error:
            reply = {"ok": False, "error": str(error), "code": "unavailable"}
        try:
            self.wfile.write(json.dumps(reply).encode() + b"\n")
        except OSError:
            pass


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("socket", type=Path)
    args = parser.parse_args()
    os.umask(0o077)
    with socketserver.UnixStreamServer(str(args.socket), Handler) as server:
        try:
            server.serve_forever()
        finally:
            args.socket.unlink(missing_ok=True)


if __name__ == "__main__":
    main()
