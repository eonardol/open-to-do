#!/usr/bin/env bash
set -euo pipefail

root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
version="${VERSION:?Imposta VERSION, per esempio VERSION=1.0.0}"
binary="${1:-$root/target/release/open-to-do}"
output_dir="${OUTPUT_DIR:-$root/dist}"
appdir="$root/target/appimage/OpenToDo.AppDir"
output="$output_dir/open-to-do-$version-linux-x86_64.AppImage"
tool="${APPIMAGETOOL:-$(command -v appimagetool || true)}"

if [[ ! -x "$binary" ]]; then
    printf 'Binario non trovato o non eseguibile: %s\n' "$binary" >&2
    exit 1
fi

if [[ -z "$tool" || ! -x "$tool" ]]; then
    printf 'appimagetool non trovato. Imposta APPIMAGETOOL con il percorso del binario.\n' >&2
    exit 1
fi

rm -rf "$appdir"
mkdir -p \
    "$appdir/usr/bin" \
    "$appdir/usr/share/applications" \
    "$appdir/usr/share/icons/hicolor/512x512/apps"

install -m755 "$binary" "$appdir/usr/bin/open-to-do"
install -m755 "$root/packaging/linux/AppRun" "$appdir/AppRun"
install -m644 "$root/assets/dev.opentodo.OpenToDo.desktop" "$appdir/open-to-do.desktop"
install -m644 "$root/assets/dev.opentodo.OpenToDo.desktop" \
    "$appdir/usr/share/applications/open-to-do.desktop"
install -m644 "$root/assets/icon.png" "$appdir/open-to-do.png"
install -m644 "$root/assets/icon.png" \
    "$appdir/usr/share/icons/hicolor/512x512/apps/open-to-do.png"
ln -s open-to-do.png "$appdir/.DirIcon"

mkdir -p "$output_dir"
rm -f "$output"
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$tool" --no-appstream "$appdir" "$output"

printf 'AppImage creata: %s\n' "$output"
