#!/usr/bin/env bash
# Build the Tauri-free interactive CLI as an external sidecar.
#
# Tauri requires target-triple-suffixed binaries in bundle.externalBin. Keeping
# this separate from fetch-sidecars.sh lets the CLI remain buildable on Termux
# without downloading the desktop media binaries.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
manifest="$root/src-tauri/Cargo.toml"
bin_dir="$root/src-tauri/binaries"
triple="${1:-${TAURI_ENV_TARGET_TRIPLE:-}}"
if [[ -z "$triple" ]]; then
  triple="$(rustc -vV | sed -n 's/^host: //p')"
fi
if [[ -z "$triple" ]]; then
  echo "could not determine the target triple" >&2
  exit 1
fi

suffix=""
case "$triple" in
  *-pc-windows-*) suffix=".exe" ;;
esac

args=(--manifest-path "$manifest" --package tsuki-cli --release)
if [[ "$triple" != "$(rustc -vV | sed -n 's/^host: //p')" ]]; then
  args+=(--target "$triple")
fi

cargo build "${args[@]}"
source="$root/src-tauri/target/$triple/release/tsuki-cli$suffix"
if [[ ! -f "$source" ]]; then
  source="$root/src-tauri/target/release/tsuki-cli$suffix"
fi
if [[ ! -f "$source" ]]; then
  echo "cargo succeeded but CLI binary was not found for $triple" >&2
  exit 1
fi
mkdir -p "$bin_dir"
install -m 0755 "$source" "$bin_dir/tsuki-cli-$triple$suffix"
printf 'Built CLI sidecar: %s\n' "$bin_dir/tsuki-cli-$triple$suffix"
