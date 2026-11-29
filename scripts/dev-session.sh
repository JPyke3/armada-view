#!/usr/bin/env bash
set -euo pipefail

fail() {
    printf 'armada-view: %s\n' "$*" >&2
    exit 1
}

container=armada-view-dev
dev_data=${XDG_DATA_HOME:-$HOME/.local/share}/armada-view
steam_home=$dev_data/steam-home
script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)

case ${1:-} in
    steam)
        [[ $# -le 2 ]] || fail "usage: $0 steam [image]"
        [[ $(uname -m) == aarch64 && $EUID != 0 ]] || fail "run rootless Podman on an ARM64 host"
        image=${2:-ghcr.io/armada-os/armada:testing}
        pull=never
        if [[ $# -eq 1 ]]; then
            pull=always
        fi

        wayland=${WAYLAND_DISPLAY:-}
        [[ -n $wayland ]] || fail "run this command from your Wayland desktop session"
        if [[ $wayland != /* ]]; then
            wayland=${XDG_RUNTIME_DIR:?}/$wayland
        fi
        [[ -S $wayland ]] || fail "no Wayland socket at $wayland"

        render_nodes=(/dev/dri/renderD*)
        render=${ARMADA_DEV_RENDER_NODE:-${render_nodes[0]}}
        [[ -c $render && -r $render && -w $render ]] || fail "cannot access GPU render node $render"

        umask 077
        mkdir -p -- "$steam_home"
        devices=(--device "$render")
        for card in /sys/class/drm/"${render##*/}"/device/drm/card*; do
            node=/dev/dri/${card##*/}
            if [[ -c $node && -r $node && -w $node ]]; then
                devices+=(--device "$node")
            fi
        done
        audio=()
        if [[ -S ${XDG_RUNTIME_DIR:-}/pulse/native ]]; then
            audio=(--volume "$XDG_RUNTIME_DIR/pulse/native:/run/armada-view-pulse:ro"
                --env PULSE_SERVER=unix:/run/armada-view-pulse)
        fi
        exec podman run --rm --init --name "$container" --pull="$pull" \
            --userns=keep-id:uid=1000,gid=1000 --user 1000:1000 --group-add keep-groups \
            --security-opt label=disable "${devices[@]}" --shm-size=1g \
            --volume "$steam_home:/var/home/armada-dev" \
            --volume "$script_dir/steam-library-feed.py:/run/armada-view-library-feed.py:ro" \
            --volume "$wayland:/run/armada-view-wayland:ro" \
            --env HOME=/var/home/armada-dev --env WAYLAND_DISPLAY=/run/armada-view-wayland \
            "${audio[@]}" --entrypoint /usr/bin/bash "$image" -euc '
                if [[ ! -f $HOME/.armada-view-seeded ]]; then
                    cp -a --no-preserve=ownership /var/home/armada/. "$HOME/"
                    touch "$HOME/.armada-view-seeded"
                fi
                XDG_RUNTIME_DIR=$(mktemp -d)
                export XDG_RUNTIME_DIR
                cd "$HOME"
                python3 /run/armada-view-library-feed.py /tmp/armada-view-steam-targets.json &
                exec dbus-run-session -- gamescope --backend wayland -e -w 1280 -h 720 -W 960 -H 540 -- \
                    /usr/libexec/armada/launch-steam -gamepadui
            '
        ;;
    view)
        [[ $# -eq 1 ]] || fail "usage: $0 view"
        container_pid=$(podman inspect --type container --format '{{.State.Pid}}' "$container" 2>/dev/null) || container_pid=0
        container_root=/proc/$container_pid/root
        steam_proc=$container_root/proc
        [[ -f $steam_home/.armada-view-seeded && -d $steam_proc ]] ||
            fail "start $0 steam first and wait for the Steam window"
        cd -- "$script_dir/.."
        runtime=$(mktemp -d "${XDG_RUNTIME_DIR:-/tmp}/armada-view-dev.XXXXXXXX")
        trap 'rm -f -- "$runtime/armada-bottom-env"; rmdir -- "$runtime"' EXIT
        printf '%s\n' WAYLAND_DISPLAY=gamescope-secondary GAMESCOPE_WAYLAND_DISPLAY=gamescope-secondary > "$runtime/armada-bottom-env"
        env -u ARMADA_VIEW_DEVICE_ENV -u ARMADA_VIEW_SELECTION \
            ARMADA_VIEW_WINDOWED=1 \
            ARMADA_VIEW_RUNTIME_DIR="$runtime" \
            ARMADA_VIEW_CONTROL_SOCKET="$runtime/view-control.sock" \
            ARMADA_VIEW_DEVICE_PROFILE=$'ARMADA_DEVICE_ID=ayn-thor\nARMADA_DEVICE_NAME="AYN Thor"\nARMADA_SECONDARY_CONNECTOR=DSI-1\nARMADA_SECONDARY_TOUCHSCREEN=bottom_touchscreen\nARMADA_PANEL_ORIENTATION=right\n' \
            XDG_CONFIG_HOME="$dev_data/view-config" \
            ARMADA_VIEW_STEAM_ROOT="$steam_home/.local/share/Steam" \
            ARMADA_VIEW_STEAM_REGISTRY="$steam_home/.steam/registry.vdf" \
            ARMADA_VIEW_STEAM_PROC="$steam_proc" \
            ARMADA_VIEW_STEAM_TARGETS="$container_root/tmp/armada-view-steam-targets.json" \
            cargo run --locked -p armada-view
        ;;
    *)
        printf 'Usage: %s steam [image]\n       %s view\n' "$0" "$0" >&2
        exit 2
        ;;
esac
