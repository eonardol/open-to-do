#!/usr/bin/env bash
set -euo pipefail

prefix="${1:-$HOME/.local}"
source_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"

install -Dm755 "$source_dir/open-to-do" "$prefix/bin/open-to-do"
install -Dm644 "$source_dir/dev.opentodo.OpenToDo.desktop" \
    "$prefix/share/applications/dev.opentodo.OpenToDo.desktop"
install -Dm644 "$source_dir/open-to-do.svg" \
    "$prefix/share/icons/hicolor/scalable/apps/open-to-do.svg"
install -Dm644 "$source_dir/open-to-do.png" \
    "$prefix/share/icons/hicolor/512x512/apps/open-to-do.png"

if command -v kbuildsycoca6 >/dev/null 2>&1; then
    kbuildsycoca6 --noincremental
fi

printf 'Open To Do installato in %s\n' "$prefix"
