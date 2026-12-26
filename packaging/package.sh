#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
[[ $(uname -sm) == 'Linux x86_64' ]]
cargo build --locked --release
name=board-view-linux-x86_64
dest="dist/$name"
mkdir -p "$dest"
install -m755 "${CARGO_TARGET_DIR:-target}/release/board-view" packaging/update.sh packaging/install.sh "$dest"
install -m644 packaging/board-view.{desktop,svg} LICENSE README.md "$dest"
git rev-parse HEAD > "$dest/REVISION"
(cd dist && tar -czf "$name.tar.gz" "$name" && sha256sum "$name.tar.gz" > "$name.tar.gz.sha256")
