# Armada Control on the bottom screen

[Settings](settings.png) is the entry to Armada Control. The game remains underneath. Settings has six groups rather than a fourth navigation tab or a list of switches over the artwork. Performance stays read-only. The same bottom-right × dismisses both sheets.

This audit covers the [Armada Control checkout at `5b7d978e`](https://github.com/armada-os/armada/tree/5b7d978e7340174dcb1d68e40076637159ee0140/decky/armada-control). It maps the plugin's user-facing controls, not every service option in Armada OS. The source entry points are `src/Content.tsx`, its four tabs, the RGB and calibration components, `src/backend.ts`, and `main.py`. The [prototype](Armada%20View.figcraft) has sample device capabilities. It neither reads hardware nor writes configuration.

## Game profiles

Source: [`tabs/Compatibility.tsx`](https://github.com/armada-os/armada/blob/5b7d978e7340174dcb1d68e40076637159ee0140/decky/armada-control/src/tabs/Compatibility.tsx), `lib/games.ts`, `lib/steamCompat.ts`, `lib/envPresets.ts`, and `system_files/usr/share/armada/{fex-profiles,env-presets}.json`.

| Location | Controls and behavior to preserve |
| --- | --- |
| [Game profiles](control-game.png) | Pick the running game, an installed game, or global defaults. Show the target before editing. A per-game change does not edit the global default. Most launch changes take effect on the next launch. |
| [Compatibility tool](compatibility-tools.png) | Separate policy choices from installed tools. Twelve sample installations fit in two columns on the Thor. Keep the current selection checked, scroll longer catalogs, and use a single column on narrow screens. The [browser picker](editors.html#tools) also supports filtering and a no-match state. Global: Follow Steam or an installed Proton tool. Show the missing-tool warning if the saved default is gone. Offer **Apply to new games** only for an explicit default. Per game: Use Default, Follow Steam, or a specific tool. Preserve explicit overrides when changing defaults. |
| Resolution | Global and per-game selection: Default, Native, 1280 × 720, or 960 × 540. Report unavailable Steam APIs and failed applies. |
| FEX | Default, Fast, Compatible, or Custom. Custom exposes TSO, x87 reduced precision, Multiblock, Vector TSO, Memcpy Set TSO, and Half Barrier TSO. Load preset values from the shipped contract. |
| CPU scheduling | Select game-process and Gamescope affinity separately. Support available all/little/big/prime core groups and ordered custom lists. Reject duplicate, reversed, or nonexistent CPU ranges before persistence. Each process has its own nice priority, −20 to +19. Show Wine CPU topology only for configured game cores. Offer the advertised CPU schedulers. |
| Reapply and restart | Reapply saved performance changes only to the selected running game. Reset per-game performance overrides separately from resetting the game. Gamescope's Vulkan realtime queue is global. Offer **Later** or an explicit restart warning that a restart closes the game and Steam. |
| Thunks and drivers | Independent host Vulkan, OpenGL, and DRM switches. Offer Turnip selection only with multiple drivers. Per-game settings can inherit. A removed driver falls back to Stable. Built-ins support ARM64 and x86 tools; user drivers are for ARM64 tools. |
| Environment | Add common or custom variables, edit names and values, and delete entries. On a game, independently disable or restore inherited variables without deleting the global values. Use preset-specific choices or text fields. Reject empty names and `=` in names. |
| Common variable catalog | The audited defaults are `DXVK_FRAME_RATE`, `MESA_LOADER_DRIVER_OVERRIDE`, `MESA_VK_WSI_PRESENT_MODE`, `PROTON_USE_WINED3D`, `PROTON_USE_WOW64`, `VKD3D_FEATURE_LEVEL`, `VKD3D_FRAME_RATE`, and `VKD3D_SHADER_MODEL`. Use the device's localized preset catalog rather than hardcoding this list. |
| Reset | Separate confirmation for the selected game and for all games. Name the scope and the affected launch options, resolution, and compatibility settings. Cancel changes nothing. |

## Power profiles

Source: [`tabs/Power.tsx`](https://github.com/armada-os/armada/blob/5b7d978e7340174dcb1d68e40076637159ee0140/decky/armada-control/src/tabs/Power.tsx), `lib/freq.ts`, and `system_files/usr/share/armada/power-profiles.conf`.

| Location | Controls and behavior to preserve |
| --- | --- |
| Profile editor | Edit Eco, Balanced, or Performance. Choosing a profile here selects an **edit target**, not the active system profile. Assign a fan curve per profile. |
| CPU policies | Select an advertised governor. On supported SoCs, choose None, Small, Medium, Large, or Custom underclock. Edit the cap for each reported CPU cluster, with its role and CPU IDs. Snap to supported frequencies. Custom caps must not be replaced with generic MHz values. |
| GPU limits | Separate minimum and maximum, from the reported frequency table. Never leave minimum above maximum. Indicate when the selected maximum exceeds the stock maximum. Hide these controls when no table exists. |
| Reset profile | Restore factory settings for this profile and clear explicit frequency overrides. Other profiles remain unchanged. |

## Cooling

Source: [`tabs/Fans.tsx`](https://github.com/armada-os/armada/blob/5b7d978e7340174dcb1d68e40076637159ee0140/decky/armada-control/src/tabs/Fans.tsx), `components/{FanCurveEditor,FanCurveEditorModal,FanCurveGraph,CreateCurveModal}.tsx`, and `py_modules/armada_control/fan_curves.py`.

| Location | Controls and behavior to preserve |
| --- | --- |
| [Curve editor](control-cooling.png) | Select a curve, show current sensor temperature and the profiles using it. Include unassigned and no-curves states. Open the fullscreen graph directly from Cooling. Drag a point on both axes and read its temperature and speed below the plot. Keep advanced commands in Options and exact values in the inspector. Support touch point movement and precise controller editing: select/steer, previous/next point, stop editing. |
| Exact points | Add, edit, and remove temperature/PWM pairs. Use 0–120 °C and raw PWM 0–255 in advanced editing. Retain at least one point. Show when a point falls below the floor and offer to lower the floor explicitly. Reset a factory curve's points into the draft. |
| Fan stop and response | Fan stop has a stop-until temperature. Any curve with fan stop forces the global floor to zero. Otherwise the minimum is adjustable from 0–100%. Separate ramp-up and ramp-down values are 1–255 per tick; smoothing is 0–99%. These response settings are shared, not per profile. |
| Manage curves | Create a named copy of a base curve. Validate the name and uniqueness. Only an unassigned non-factory curve is deletable. Confirm the named deletion. |
| Save and revert | Curves and response settings share a draft. Save writes them together, Revert discards the draft, and an unsuccessful save retains it. Do not silently save by closing the editor. |
| Charging fan | The original **Min Charging Fan Speed** lives in `tabs/Settings.tsx`. It belongs in Cooling here. This is a separate immediate setting, not part of the curve draft. Hide it on SM8250. Convert percentage to PWM at the boundary. |

## Input and lighting

Source: [`tabs/Settings.tsx`](https://github.com/armada-os/armada/blob/5b7d978e7340174dcb1d68e40076637159ee0140/decky/armada-control/src/tabs/Settings.tsx), `components/{Calibration,RgbLighting}.tsx`, and `py_modules/armada_control/{controller,calibration,rgb}.py`.

| Location | Controls and behavior to preserve |
| --- | --- |
| Emulation | Use the device's supported InputPlumber targets. The source recognizes Steam Deck, Xbox Series, Xbox 360, and DualSense. |
| Calibration | Show both sticks and LT/RT response. Read-only inspection remains useful on controllers that cannot save. On writable devices start capture, hold each stick at all four edges, pull both triggers fully, then save. Also expose reset to defaults and close. Begin/end the input capture session so calibration never operates Steam behind it. Wait for controller restoration on exit. |
| Gyro and gestures | Enable gyro only on supported devices. Show orientation only when enabled: default or reversed pitch/roll, pitch/yaw, or roll/yaw. Preserve an existing custom `gyro.conf` as a reported value, not a new preset. Steam edge-swipe gestures have a separate switch. |
| [RGB lighting](control-lighting.png) | Hide the group if unsupported. Show a rainbow hue rail (0–359°), a saturation rail (0–100%), and a brightness rail together with an output swatch. The [touch study](editors.html#rgb) updates the swatch as the finger moves. A single switch enables lighting. Smart brightness follows the display with a maximum of 1–100%; manual brightness is 0–100%. Other lighting adjustments are inactive when lighting is off. |

## Displays and system

Source: `tabs/Settings.tsx`, [`components/PanelCalibration.tsx`](https://github.com/armada-os/armada/blob/5b7d978e7340174dcb1d68e40076637159ee0140/decky/armada-control/src/components/PanelCalibration.tsx), `lib/lowPowerDownloads.ts`, `py_modules/armada_control/system.py`, and the existing `system_files/usr/libexec/armada/armada-control` helper.

| Location | Controls and behavior to preserve |
| --- | --- |
| Bottom display | Experimental bottom-session enable/disable is not the brightness slider. Changing the session can remove this UI. Confirm first and identify the main-screen Armada Control recovery path. Brightness is 0–100%, only when supported and the display is active. Preserve the companion's existing read-only device, connector, touchscreen, and resolution page. |
| Refresh calibration | Gate on panel support. Show measured Hz and signed offset, auto calibration, slower/faster steps with range limits, restore default, save, and cancel. Cancel waits for pending work and restores the opening live values. Report failures to measure or restore. This is not an FPS limiter. |
| Sleep and downloads | Advertised sleep modes only: native s2idle, fake, and deep where available. Download while asleep offers Steam's prompt during an active download. Show the battery opt-in only if enabled. The actual offer on battery requires **more than 20%**. |
| Connections | Enable/disable SSH. USB file transfer enables MTP until shutdown; it is not a persistent sharing preference. |
| Desktop | Plasma Desktop or Plasma Mobile only if more than one mode is available. Do not confuse this with turning on the experimental bottom session. |
| Diagnostics | Toggle sleep logs. OS and ABL versions are informational. Show unknown when the host does not report them. |

## Integration boundary

`src/index.tsx` also registers Steam lock mirroring, download/sleep interception, profile-name localization, and compatibility-policy migration, install watching, and handled-app bookkeeping. These are background behaviors, not missing user switches. Keep one owner while Decky and the companion coexist. In particular, the companion must not expose settings through Steam's lock screen.

The native shell cannot call `window.settingsStore`, Steam client objects, or Decky's `call()` directly. Use a narrow bridge for Steam-owned settings and the existing validated Armada service for device operations. Treat a missing bridge as unavailable, not as an invitation to write files or run commands from UI values. On failure restore the last confirmed value and keep a useful error near the control.

## Prototype boundaries

The picker values are examples, not a device capability whitelist. Figcraft shows the control layout, discrete slider positions, example fan drags, and tool selection. The [interactive editors](editors.html) define continuous drag behavior: use hue, saturation, and brightness together, move fan points without crossing adjacent temperatures, add or remove points, and save or discard the preview draft. The browser keeps changes in memory until reload. Neither prototype captures controller input, executes confirmed hardware actions, or persists device policy. Native integration still needs capability discovery, validation, persistence, and on-device verification.
