# Live Armada Control and Steam selection

The [R1 image](https://github.com/JPyke3/armada/tree/79e5c74f2877045e6d67341622f7f900d8189905/decky/armada-control) bundles both halves of the Armada Control Decky plugin. The image enables the companion with `ARMADA_VIEW_CONTROL=1` in a `plugin_loader.service` drop-in. Build the plugin and native shell together when testing an image.

In an unlocked Game Mode session, View connects to `/run/armada/view-control.sock`. The owner is root, the group is the primary group of the session account, and the mode is `0660`. The plugin uses `ARMADA_SESSION_USER` or `armada` if unset. A conflicting `DECKY_USER` prevents startup. The [companion protocol](PROTOCOL.md) covers the methods and authorization checks.

Decky also reports the highlighted library tile in `/run/armada/view-focus`. A change of focus updates the artwork without opening the game. The optional numeric account ID selects the active user's custom Steam grid artwork. The running game takes priority. If reports stop for two seconds, View falls back to the visible Steam route. Steam lock or plugin shutdown clears the report.

Use the following checks from the image repository's `decky/armada-control` directory.

```sh
PYTHONDONTWRITEBYTECODE=1 PYTHONPATH=py_modules python3 -m unittest discover -s tests
npm test
npm run build
```

To disable the companion, override `ARMADA_VIEW_CONTROL=0` for `plugin_loader.service` and restart the unit. The client never falls back to the root control socket.
