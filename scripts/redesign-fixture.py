#!/usr/bin/env python3
"""Isolated Armada Control fixture for recording the native window. No system writes."""

import argparse
import copy
import json
import math
import os
import socketserver
from pathlib import Path


def choices(**items):
    return [{"data": key.replace("_", "-"), "label": label} for key, label in items.items()]


response = {"ramp_up": 36, "ramp_down": 6, "smoothing": 0.50, "min_pwm": 51}
curves = {
    "quiet": {**response, "label": "Quiet", "curve": "0:0,55:0,55:51,65:64,80:166,99:255"},
    "moderate": {**response, "label": "Moderate", "curve": "0:51,55:51,72:76,78:102,84:153,90:204,96:255"},
    "aggressive": {**response, "label": "Aggressive", "curve": "0:51,50:102,65:153,75:204,90:255", "ramp_up": 48},
}
profiles = {
    profile: {"label": profile.title(), "fan_curve": curve, "cpu_governor": "schedutil",
              "cpu_underclock": "none", "cpu_max": "1.00", "cpu_max_policy0": 2265600,
              "gpu_min": "0.00", "gpu_max": "1.00", "gpu_min_mhz": 200, "gpu_max_mhz": 900}
    for profile, curve in (("eco", "quiet"), ("balanced", "moderate"), ("performance", "aggressive"))
}
power = {"general": {"default_profile": "balanced"}, "profiles": profiles,
         "fan_curves": curves, "fan": {"charging_pwm": "51", **{key: str(value) for key, value in response.items()}},
         "underclocks": {"SM8550": {"mild": {"cpu_max_policy0": "1804800"}}}}
config = {"power": copy.deepcopy(power), "powerDefaults": power, "cpuDeviceClass": "SM8550",
          "freqLimits": {"gpuMhz": [200, 320, 430, 550, 680, 800, 900, 1000], "gpuStockMaxMhz": 900,
                         "cpuPolicies": [{"id": 0, "cpus": "0-2", "khz": [614400, 844800, 1804800, 2265600],
                                          "mhz": [614.4, 844.8, 1804.8, 2265.6]}],
                         "cpuTopology": {"little": "0-2", "big": "3-6", "prime": "7"}},
          "perf": {"governors": ["schedutil", "performance", "powersave"], "schedulers": ["eevdf", "lavd"],
                   "cpuCount": 8, "corePresets": choices(all="All cores", little="Little cores", big="Big cores", prime="Prime core")},
          "tweaks": {"global": {}, "games": {}}, "tweaksDefaults": {"global": {}, "games": {}}, "installedGames": [],
          "fexProfiles": {"fast": {"label": "Fast"}, "compatible": {"label": "Compatible"}},
          "turnipDrivers": [{"id": "stable", "label": "Stable", "version": "1"}, {"id": "experimental", "label": "Experimental", "version": "2"}],
          "envPresets": [{"name": "DXVK_FRAME_RATE", "description": "Maximum frame rate", "example": "60"}],
          "rgbSupported": True, "hdrSupported": True, "autoHdrSupported": True, "launchPlugins": [],
          "protonDefaults": [], "osVersion": "Armada OS · fixture", "ablVersion": "AYN Thor · fixture",
          "bottomScreenSupported": True, "bottomScreenEnabled": True, "bottomScreenBrightnessSupported": True,
          "bottomScreenActive": True, "bottomScreenBrightness": 65, "bottomScreenBrightnessSync": False,
          "panelCalibrationSupported": False, "chargingFanSupported": True, "chargingFanPwm": 51,
          "sshEnabled": False, "swipeGesturesEnabled": True, "gyro": {"supported": True, "enabled": True, "orientation": "default"},
          "mtpEnabled": False, "desktopMode": "desktop", "desktopModes": choices(desktop="Plasma Desktop", mobile="Plasma Mobile"),
          "sleepMode": "s2idle", "sleepModes": choices(s2idle="Native sleep", fake="Fake sleep"),
          "controllerType": "deck-uhid", "controllerTypes": choices(deck_uhid="Steam Deck", xbox_series="Xbox Series", xb360="Xbox 360", ds5="DualSense")}

rgb = {"version": 1, "enabled": True, "linkBrightness": False, "color": "0080ff",
       "saturation": 85, "maxBrightness": 100, "brightness": 60}


def fans_state():
    power = config["power"]
    return {
        "fanCurves": power["fan_curves"], "factoryFanCurves": curves,
        "fanSettings": response, "factoryFanSettings": response,
        "profiles": {key: {"label": profile["label"], "fan_curve": profile["fan_curve"]}
                     for key, profile in power["profiles"].items()},
        "activeProfile": power["general"]["default_profile"], "currentTemp": 62,
    }


def act(method, args):
    if method == "get_config":
        return config
    if method == "get_rgb":
        return rgb
    if method == "set_rgb":
        rgb.update(zip(("enabled", "linkBrightness", "color", "saturation", "maxBrightness", "brightness"), args))
        return rgb
    if method == "get_fans_state":
        return fans_state()
    if method == "save_fan_curves":
        changed, deleted = args
        if not isinstance(changed, dict) or not isinstance(deleted, list):
            raise ValueError("Expected changed fan curves and deleted IDs")
        saved = config["power"]["fan_curves"]
        assigned = {profile["fan_curve"] for profile in config["power"]["profiles"].values()}
        if any(key in changed or key in curves or key in assigned or key not in saved for key in deleted):
            raise ValueError("Cannot delete a built-in, assigned, changed, or unknown curve")
        for curve in changed.values():
            if not isinstance(curve["label"], str) or not isinstance(curve["curve"], str):
                raise ValueError("Expected fan curve label and points")
            for key, minimum, maximum in (("ramp_up", 1, 255), ("ramp_down", 1, 255),
                                          ("smoothing", 0, 0.99), ("min_pwm", 0, 255)):
                value = curve[key]
                if type(value) not in (int, float) or not minimum <= value <= maximum:
                    raise ValueError(f"Invalid fan curve {key}")
        saved.update(changed)
        for key in set(deleted):
            del saved[key]
        return fans_state()
    if method == "get_current_temp":
        return 62
    if method == "save_power_profile":
        key, fields = args
        for field in ("cpu_governor", "cpu_underclock", "fan_curve"):
            if not isinstance(fields[field], str):
                raise ValueError(f"Invalid power profile {field}")
        for field in ("cpu_max", "gpu_min", "gpu_max"):
            if field in fields and (not isinstance(fields[field], str) or not math.isfinite(float(fields[field]))):
                raise ValueError(f"Invalid power profile {field}")
        profile = config["power"]["profiles"][key]
        profile.update(fields)
        for field in ("cpu_max_policy0", "gpu_min_mhz", "gpu_max_mhz"):
            if profile[field] is None:
                profile[field] = profiles[key][field]
        return config
    if method == "get_panel_calibration":
        return {"supported": False}
    if method == "get_sleep_logs_enabled":
        return config.setdefault("sleepLogsEnabled", False)
    if method == "get_bottom_screen_active":
        return config["bottomScreenActive"]
    if method == "set_bottom_screen_brightness_sync":
        enabled, = args
        if type(enabled) is not bool:
            raise ValueError("Expected a brightness sync state")
        config["bottomScreenBrightnessSync"] = enabled
        return enabled
    if method == "set_bottom_screen_brightness":
        brightness, = args
        if type(brightness) is not int or not 0 <= brightness <= 100:
            raise ValueError("Invalid bottom brightness")
        config["bottomScreenBrightness"] = brightness
        return brightness
    if method == "set_charging_fan_pwm":
        pwm, = args
        if type(pwm) is not int or not 0 <= pwm <= 255:
            raise ValueError("Invalid charging fan speed")
        config["power"]["fan"]["charging_pwm"] = str(pwm)
        config["chargingFanPwm"] = pwm
        return pwm
    if method == "reapply_perf":
        return {"pids": 1}
    field = {
        "set_bottom_screen_enabled": "bottomScreenEnabled",
        "set_controller_type": "controllerType", "set_swipe_gestures_enabled": "swipeGesturesEnabled",
        "set_desktop_mode": "desktopMode", "set_sleep_mode": "sleepMode",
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
            reply = {"ok": False, "error": str(error), "code": "invalid_request"}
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
