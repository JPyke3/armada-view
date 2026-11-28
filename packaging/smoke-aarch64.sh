#!/usr/bin/env bash
set -euo pipefail

dist=$(realpath "$1")
runtime=$(mktemp -d "$HOME/.armada-view-ci.XXXXXX")
export XDG_RUNTIME_DIR="$runtime"
export WAYLAND_DISPLAY=gamescope-secondary

cleanup() {
    kill "$compositor" 2>/dev/null || true
    wait "$compositor" 2>/dev/null || true
    rm -rf -- "$runtime"
}

weston --no-config --backend=headless-backend.so --shell=kiosk-shell.so --use-pixman \
    --socket=wayland-test --idle-time=0 \
    --log="$runtime/weston.log" &
compositor=$!
trap cleanup EXIT
for _ in {1..50}; do
    [[ ! -S "$runtime/wayland-test" ]] || break
    sleep 0.2
done
if [[ ! -S "$runtime/wayland-test" ]]; then
    cat "$runtime/weston.log" >&2
    exit 1
fi

ln -s wayland-test "$runtime/$WAYLAND_DISPLAY"
cat > "$runtime/armada-bottom-env" <<'EOF'
WAYLAND_DISPLAY=gamescope-secondary
GAMESCOPE_WAYLAND_DISPLAY=gamescope-secondary
EOF
cat > "$runtime/device-env" <<'EOF'
ARMADA_DEVICE_ID=ayn-thor
ARMADA_DEVICE_NAME=AYN\ Thor
ARMADA_SECONDARY_CONNECTOR=DSI-1
ARMADA_SECONDARY_TOUCHSCREEN=bottom_touchscreen
ARMADA_PANEL_ORIENTATION=right
EOF

check_window() {
    local package=$1
    shift
    local log="$runtime/$package.log"
    timeout --kill-after=2s 20s "$@" > "$log" 2>&1 &
    local pid=$!
    local ready=1
    for _ in {1..100}; do
        if grep -qF 'set_title("Armada View - No game")' "$log" &&
            grep -qE 'wl_surface[@#][0-9]+\.attach\(wl_buffer[@#]' "$log"; then
            ready=0
            break
        fi
        kill -0 "$pid" 2>/dev/null || break
        sleep 0.2
    done
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
    if (( ready )); then
        cat "$log" >&2
        return 1
    fi
    printf '%s rendered the Armada View window\n' "$package"
}

check_window AppImage env APPIMAGE_EXTRACT_AND_RUN=1 WAYLAND_DEBUG=client \
    ARMADA_VIEW_DEVICE_ENV="$runtime/device-env" "$dist/armada-view-aarch64.AppImage"
check_window Flatpak flatpak run --user --no-documents-portal --env=WAYLAND_DEBUG=client \
    --env="ARMADA_VIEW_RUNTIME_DIR=$runtime" \
    --env="ARMADA_VIEW_DEVICE_PROFILE=$(cat "$runtime/device-env")" io.github.JPyke3.ArmadaView
