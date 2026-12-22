#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 2 ]]; then
    echo "Usage: $0 ARMADA_VIEW_BINARY OUTPUT_DIR" >&2
    exit 2
fi

binary=$1
output_dir=$2
packaging_dir=$(dirname -- "${BASH_SOURCE[0]}")
app_id=io.github.JPyke3.ArmadaView
desktop_file="$packaging_dir/$app_id.desktop"
icon="$packaging_dir/$app_id.png"

mkdir -p -- "$output_dir"
workdir=$(mktemp -d "$output_dir/.armada-view.XXXXXX")
trap 'rm -rf -- "$workdir"' EXIT

curl -fLsS --retry 3 \
    https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-aarch64.AppImage \
    -o "$workdir/appimagetool"
curl -fLsS --retry 3 \
    https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-aarch64 \
    -o "$workdir/runtime-aarch64"
(
    cd -- "$workdir"
    sha256sum --check <<'CHECKSUMS'
f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158  appimagetool
00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444  runtime-aarch64
CHECKSUMS
)
chmod +x -- "$workdir/appimagetool"

appdir="$workdir/ArmadaView.AppDir"
install -Dm755 -- "$binary" "$appdir/usr/bin/armada-view"
install -Dm644 -- "$desktop_file" "$appdir/$app_id.desktop"
install -Dm644 -- "$icon" "$appdir/$app_id.png"
ln -s usr/bin/armada-view "$appdir/AppRun"
ARCH=aarch64 "$workdir/appimagetool" --appimage-extract-and-run --no-appstream \
    --runtime-file "$workdir/runtime-aarch64" \
    "$appdir" "$workdir/armada-view-aarch64.AppImage"

flatpak_dir="$workdir/flatpak"
mkdir -p "$flatpak_dir"/{usr,var}
install -Dm755 -- "$binary" "$flatpak_dir/files/bin/armada-view"
install -Dm644 -- "$desktop_file" "$flatpak_dir/files/share/applications/$app_id.desktop"
install -Dm644 -- "$icon" "$flatpak_dir/files/share/icons/hicolor/128x128/apps/$app_id.png"
cat > "$flatpak_dir/metadata" <<METADATA
[Application]
name=$app_id
runtime=org.freedesktop.Platform/aarch64/25.08
sdk=org.freedesktop.Sdk/aarch64/25.08
METADATA
flatpak build-finish --command=armada-view --socket=wayland --device=dri \
    --filesystem=xdg-run/armada-bottom-env:ro \
    --filesystem=xdg-run/armada-view-feed:ro \
    --filesystem=xdg-run/armada-view-frames:ro \
    --filesystem=/run/armada/view-control.sock:ro \
    --filesystem='~/.local/share/armada-view/mangohud:ro' \
    --filesystem='~/.local/share/Steam:ro' "$flatpak_dir"
flatpak build-export --arch=aarch64 "$workdir/repo" "$flatpak_dir" stable
flatpak build-bundle --arch=aarch64 --runtime-repo=https://flathub.org/repo/flathub.flatpakrepo \
    "$workdir/repo" "$workdir/armada-view-aarch64.flatpak" "$app_id" stable

mv -- "$workdir/armada-view-aarch64."{AppImage,flatpak} "$output_dir/"
