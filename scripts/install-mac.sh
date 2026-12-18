#!/bin/sh
# Builds the release app and puts it in /Applications (macOS only).
set -eu

if [ "$(uname -s)" != "Darwin" ]; then
  echo "This command works only on macOS." >&2
  exit 1
fi

cd "$(dirname "$0")/.."

SRC="src-tauri/target/release/bundle/macos/Siphon.app"
DEST="/Applications/Siphon.app"

# A local build makes no update files, so it needs no signing key.
npm run tauri -- build --bundles app --config '{"bundle":{"createUpdaterArtifacts":false}}'

if pgrep -f "$DEST/Contents/MacOS/" >/dev/null; then
  echo "Siphon is running. Quit it and run this command again." >&2
  exit 1
fi

rm -rf "$DEST"
ditto "$SRC" "$DEST"
echo "Installed $DEST"
