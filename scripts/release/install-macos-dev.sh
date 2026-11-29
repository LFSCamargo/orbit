#!/usr/bin/env bash
# Build a release Orbit in dev mode and install it as /Applications/Orbit Dev.app,
# next to (never over) the production Orbit.app.
#
# Dev mode (ORBIT_DEV_MODE=1, see apps/desktop/src-tauri/build.rs): the
# "DEV MODE" app icons and no self-updates. The bundle has its own name and
# identifier (com.orbit.launcher.dev) but uses the same library and data in
# ~/Library/Application Support/Orbit/, which this script never touches.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"

DESKTOP_DIR="$ROOT/apps/desktop"
APP_NAME="Orbit Dev"
DEST_DIR="${ORBIT_DEV_INSTALL_DIR:-/Applications}"
DEST="$DEST_DIR/$APP_NAME.app"
DEV_CONFIG="$DESKTOP_DIR/src-tauri/tauri.dev.conf.json"
FLAVOR_CONFIG='{"productName":"Orbit Dev","identifier":"com.orbit.launcher.dev","bundle":{"createUpdaterArtifacts":false}}'

usage() {
  cat <<EOF
Usage: scripts/release/install-macos-dev.sh

Build Orbit in release mode with dev mode on (DEV MODE icons, no self-updates)
and install it as $DEST. The production Orbit.app and
~/Library/Application Support/Orbit/ are left alone.

ORBIT_DEV_INSTALL_DIR installs somewhere other than /Applications.
EOF
}

case "${1:-}" in
  -h | --help)
    usage
    exit 0
    ;;
  "") ;;
  *)
    echo "Unknown option: $1" >&2
    usage >&2
    exit 1
    ;;
esac

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "error: Orbit Dev builds must run on macOS (Darwin)." >&2
  exit 1
fi
command -v bun >/dev/null 2>&1 || { echo "error: bun is required." >&2; exit 1; }
command -v cargo >/dev/null 2>&1 || { echo "error: Rust/cargo is required. Install via https://rustup.rs" >&2; exit 1; }

case "$(uname -m)" in
  arm64) TARGET="aarch64-apple-darwin" ;;
  x86_64) TARGET="x86_64-apple-darwin" ;;
  *)
    echo "error: unsupported machine architecture: $(uname -m)" >&2
    exit 1
    ;;
esac

# Replacing the bundle under a running Orbit Dev would crash it mid-session.
if pgrep -f "$DEST/Contents/MacOS/" >/dev/null 2>&1; then
  echo "error: $APP_NAME is running. Quit it, then run this again." >&2
  exit 1
fi

echo "==> Orbit Dev (release build, dev mode)"
echo "    target:  $TARGET"
echo "    install: $DEST"
echo

echo "==> Tauri build"
# CI=true skips the Finder layout script (see release-macos.sh); only the .app is bundled.
ORBIT_DEV_MODE=1 CI=true bun run --cwd "$DESKTOP_DIR" tauri build --target "$TARGET" --bundles app \
  --config "$DEV_CONFIG" --config "$FLAVOR_CONFIG"
echo

APP_SRC="$DESKTOP_DIR/src-tauri/target/$TARGET/release/bundle/macos/$APP_NAME.app"
if [[ ! -d "$APP_SRC" ]]; then
  echo "error: no bundle at $APP_SRC" >&2
  exit 1
fi

echo "==> Linked libraries"
node "$ROOT/scripts/release/check-linkage.mjs" "$APP_SRC/Contents/MacOS/Orbit"

echo "==> Installing $APP_NAME"
mkdir -p "$DEST_DIR"
# Only the Orbit Dev bundle is replaced; it holds no user data.
if [[ -d "$DEST" ]]; then
  rm -rf "$DEST"
fi
ditto "$APP_SRC" "$DEST"
echo "    installed $DEST"
# The release bundle folder is shared with release:macos; leave only its own builds there.
rm -rf "$APP_SRC"
