# Enable live Armada Control

Armada View uses an optional companion socket served by the existing Armada Control Decky plugin. No patch is required to build Armada View. Without the patched plugin, live settings are unavailable. See the [companion protocol](PROTOCOL.md) for request formats, supported methods, and lock behavior.

## Build the paired plugin

1. Check out Armada OS at `5b7d978e7340174dcb1d68e40076637159ee0140` in a separate working copy.
2. Run `git apply --check /path/to/armada-view/integration/armada-control/0001-decky-view-control.patch` in that copy.
3. Run `git apply /path/to/armada-view/integration/armada-control/0001-decky-view-control.patch`.
4. Rebuild the Armada image with the patched source. The `decky-build` stage in Armada's `Containerfile` bundles the frontend. `build_files/45-install-decky-plugins.sh` installs that bundle and the Python backend together. Do not mix an old frontend bundle with the patched backend.

From `decky/armada-control`, run the bridge tests without root or Armada hardware:

```sh
PYTHONDONTWRITEBYTECODE=1 PYTHONPATH=py_modules python3 -m unittest discover -s tests -p test_view_control.py
```

## Opt in on your Armada device

Set the following in an administrator-managed drop-in for `plugin_loader.service`:

```ini
[Service]
Environment=ARMADA_VIEW_CONTROL=1
```

Reboot into Game Mode with the paired plugin. With an unlocked Steam session, the Armada View client connects to `/run/armada/view-control.sock`. The expected owner is `root` and the expected group is the primary group of Armada's session account. The mode is `0660`.

The Armada View Flatpak manifest grants access to this socket only. If the socket starts after the Flatpak, close and reopen Armada View. The Flatpak cannot access the root control socket.

The plugin uses `ARMADA_SESSION_USER` or `armada` if unset, like the Armada system daemon. If you set `ARMADA_SESSION_USER`, use the same account for both services. A conflicting `DECKY_USER` prevents the bridge from starting.

To disable live control, remove the drop-in and restart `plugin_loader.service` or reboot. Armada View does not switch to the root socket or request elevated privileges.
