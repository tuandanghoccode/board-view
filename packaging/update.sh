#!/usr/bin/env bash
# Manual, per-user updates. Never build a different commit from the one confirmed in the UI.
set -euo pipefail
repo='git@github.com:tuandanghoccode/board-view.git'
export GIT_SSH_COMMAND='ssh -o BatchMode=yes -o StrictHostKeyChecking=yes -o ConnectTimeout=12'
export GIT_TERMINAL_PROMPT=0
export PATH="$HOME/.cargo/bin:$PATH"
head=$(git ls-remote --exit-code "$repo" refs/heads/main | cut -f1)
[[ "$head" =~ ^[0-9a-f]{40}$ ]] || { echo "Invalid main revision" >&2; exit 1; }
case ${1:-} in
  check) echo "$head" ;;
  apply)
    [[ ${2:-} == "$head" ]] || { echo "main đã thay đổi. Hãy kiểm tra lại." >&2; exit 1; }
    command -v cargo >/dev/null || { echo "Cần Rust Cargo để cập nhật" >&2; exit 1; }
    cache="${XDG_CACHE_HOME:-$HOME/.cache}/board-view"
    mkdir -p "$cache"
    exec 9>"$cache/update.lock"
    flock -n 9 || { echo "Boardview đang cập nhật" >&2; exit 1; }
    work=$(mktemp -d "$cache/source.XXXXXXXX")
    trap 'rm -rf -- "$work"' EXIT
    git clone --depth=1 --branch main --single-branch "$repo" "$work"
    [[ $(git -C "$work" rev-parse HEAD) == "$head" ]] || { echo "Commit đã thay đổi" >&2; exit 1; }
    export CARGO_TARGET_DIR="$cache/target"
    (cd "$work" && bash packaging/package.sh && bash dist/board-view-linux-x86_64/install.sh)
    ;;
  *) echo "Usage: update.sh check | apply <commit>" >&2; exit 2 ;;
esac
