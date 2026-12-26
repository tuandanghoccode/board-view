#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")"
dest="$HOME/.local/lib/board-view"
bin="$HOME/.local/bin"
apps="$HOME/.local/share/applications"
icons="$HOME/.local/share/icons/hicolor/scalable/apps"
mkdir -p "$dest" "$bin" "$apps" "$icons"
if [[ -e "$bin/board-view" && "$(readlink "$bin/board-view" || true)" != "$dest/board-view" ]]; then
    echo "An unrelated launcher already exists at $bin/board-view" >&2
    exit 1
fi
if [[ -e "$dest/board-view" && ! -f "$dest/REVISION" ]]; then
    echo "Unmanaged installation detected in $dest" >&2
    exit 1
fi
install -m644 board-view.svg "$icons/board-view.svg"
sed "s|^Exec=.*|Exec=\"$bin/board-view\" %f|" board-view.desktop > "$apps/board-view.desktop"
# Rename the completed files so a running process can keep its old executable.
for item in update.sh board-view REVISION; do
    mode=755
    if [[ $item == REVISION ]]; then mode=644; fi
    install -m "$mode" "$item" "$dest/.$item.new"
    mv -fT "$dest/.$item.new" "$dest/$item"
done
ln -sfn "$dest/board-view" "$bin/board-view"
if command -v update-desktop-database >/dev/null; then update-desktop-database "$apps" || true; fi
echo "Installed $bin/board-view"
