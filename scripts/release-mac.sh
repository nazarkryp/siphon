#!/usr/bin/env bash
# Builds a signed Siphon release for macOS (Apple Silicon) and uploads it to App Center.
# Steps and the needed keys: docs/release.md.
#
# Usage: release-mac.sh [--version patch|minor|major|X.Y.Z] [--channel stable|beta] [--notes FILE]
#                       [--draft] [--rebuild]
#
# The script publishes the release. --draft only uploads, so another machine can add its files
# and publish.
# --version sets the new version in tauri.conf.json, package.json, package-lock.json and
# Cargo.toml. Without it, the script keeps the current version.
#
# The script builds only when the build of this version is missing, or when a file that goes into
# the build is newer than it (see newer_input). --rebuild always builds.
set -euo pipefail

SERVER="https://app.nkryp.dev"
APP="siphon"
KEY_FILE="$HOME/.tauri/siphon.key"

fail() { echo "error: $*" >&2; exit 1; }

# Loads NAME=value lines from a file into the environment. A variable that is already set wins.
# The file is read as data, never run as a script.
load_env() {
  local file="$1" line name value n=0
  [ -f "$file" ] || return 0
  while IFS= read -r line || [ -n "$line" ]; do
    n=$((n + 1))
    line="${line%$'\r'}"
    line="${line#"${line%%[![:space:]]*}"}"
    case "$line" in ""|"#"*) continue ;; esac
    line="${line#export }"
    case "$line" in *=*) ;; *) fail "$file line $n has no NAME=value." ;; esac
    name="${line%%=*}"
    name="${name%"${name##*[![:space:]]}"}"
    value="${line#*=}"
    value="${value#"${value%%[![:space:]]*}"}"
    value="${value%"${value##*[![:space:]]}"}"
    [[ "$name" =~ ^[A-Za-z_][A-Za-z0-9_]*$ ]] || fail "$file line $n has a bad name."
    if [ "${#value}" -ge 2 ]; then
      case "$value" in \"*\"|\'*\') value="${value:1:${#value}-2}" ;; esac
    fi
    [ -n "${!name:-}" ] || export "$name=$value"
  done < "$file"
}

# Prints the first file that goes into the build and is newer than the file $1. Not inputs: the
# dot folders of tools, *.local, build output, docs, the site, the release scripts and Markdown.
# Anything else counts, so a new input causes a build rather than a stale release.
newer_input() {
  find . -mindepth 1 \( -path './.*' -o -path './*.local' -o -path ./node_modules -o -path ./dist \
    -o -path ./publish -o -path ./docs -o -path ./site -o -path ./scripts \
    -o -path ./src-tauri/target -o -path ./src-tauri/gen \) -prune \
    -o -type f ! -name '*.md' ! -name '.DS_Store' -newer "$1" -print -quit
}

# Prints the version after $1 (X.Y.Z): patch, minor, major or an exact X.Y.Z.
next_version() {
  local current="$1" want="$2"
  [[ "$current" =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)$ ]] || fail "the current version $current is not X.Y.Z."
  local major="${BASH_REMATCH[1]}" minor="${BASH_REMATCH[2]}" patch="${BASH_REMATCH[3]}"
  case "$want" in
    patch) echo "$major.$minor.$((patch + 1))" ;;
    minor) echo "$major.$((minor + 1)).0" ;;
    major) echo "$((major + 1)).0.0" ;;
    *)
      [[ "$want" =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)$ ]] || fail "--version must be patch, minor, major or X.Y.Z."
      local w=$(( BASH_REMATCH[1] * 1000000000000 + BASH_REMATCH[2] * 1000000 + BASH_REMATCH[3] ))
      local c=$(( major * 1000000000000 + minor * 1000000 + patch ))
      [ "$w" -ge "$c" ] || fail "--version $want is lower than the current version $current."
      echo "$want" ;;
  esac
}

# Writes version $1 into every file that holds the app version.
set_version() {
  local tmp
  tmp="$(mktemp)"
  jq --arg v "$1" '.version = $v' src-tauri/tauri.conf.json > "$tmp" && mv "$tmp" src-tauri/tauri.conf.json
  npm version "$1" --no-git-tag-version --allow-same-version >/dev/null
  sed -i '' "1,/^version = /s/^version = \".*\"/version = \"$1\"/" src-tauri/Cargo.toml
}

channel="stable" notes="" publish=1 rebuild=0 new_version=""
while [ $# -gt 0 ]; do
  case "$1" in
    --version) [ $# -ge 2 ] || fail "--version needs a value."; new_version="$2"; shift 2 ;;
    --channel) [ $# -ge 2 ] || fail "--channel needs a value."; channel="$2"; shift 2 ;;
    --notes) [ $# -ge 2 ] || fail "--notes needs a value."; notes="$2"; shift 2 ;;
    --draft) publish=0; shift ;;
    --rebuild) rebuild=1; shift ;;
    *) fail "unknown option: $1. Usage: release-mac.sh [--version patch|minor|major|X.Y.Z] [--channel stable|beta] [--notes FILE] [--draft] [--rebuild]" ;;
  esac
done

[ "$(uname -s)" = "Darwin" ] && [ "$(uname -m)" = "arm64" ] || fail "this script works only on a Mac with Apple Silicon."
command -v jq >/dev/null 2>&1 || fail "jq is not installed."
cd "$(dirname "$0")/.."
load_env .env

CONF="src-tauri/tauri.conf.json"
case "$(jq -r '.plugins.updater.pubkey' "$CONF")" in
  ""|SET-ME*) fail "plugins.updater.pubkey in $CONF has no public key. See docs/release.md." ;;
esac
[ -n "${APP_CENTER_API_KEY:-}" ] || fail "the environment variable APP_CENTER_API_KEY is empty."
[ -z "$notes" ] || [ -f "$notes" ] || fail "notes file not found: $notes"
# publish.sh runs from the repository root, so it gets the notes path as an absolute path.
[ -z "$notes" ] || notes="$(cd "$(dirname "$notes")" && pwd)/$(basename "$notes")"

version="$(jq -r '.version' "$CONF")"
if [ -n "$new_version" ]; then
  next="$(next_version "$version" "$new_version")"
  if [ "$next" != "$version" ]; then
    set_version "$next"
    echo "Version: $version -> $next"
    version="$next"
  fi
fi
BUNDLE="src-tauri/target/release/bundle"
update="$BUNDLE/macos/Siphon.app.tar.gz"
installer="$BUNDLE/dmg/Siphon_${version}_aarch64.dmg"

reason=""
if [ "$rebuild" -eq 1 ]; then
  reason="--rebuild"
elif [ ! -f "$update" ] || [ ! -f "$update.sig" ] || [ ! -f "$installer" ]; then
  reason="no build of $version yet"
else
  changed="$(newer_input "$update")"
  [ -z "$changed" ] || reason="${changed#./} changed"
fi

if [ -n "$reason" ]; then
  if [ -z "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then
    [ -f "$KEY_FILE" ] || fail "no signing key: set TAURI_SIGNING_PRIVATE_KEY or create $KEY_FILE."
    TAURI_SIGNING_PRIVATE_KEY="$(cat "$KEY_FILE")"
    export TAURI_SIGNING_PRIVATE_KEY
  fi
  echo "Building Siphon $version for macOS (arm64): $reason ..."
  npm run tauri -- build --bundles app,dmg
else
  echo "Nothing changed since the last build of Siphon $version. Using it. (--rebuild builds again.)"
fi

[ -f "$update" ] && [ -f "$update.sig" ] || fail "the build wrote no $update with a .sig file."
[ -f "$installer" ] || fail "the build wrote no $installer."

out="publish/macos-arm64"
rm -rf "$out"
mkdir -p "$out/update" "$out/installer"
cp "$update" "$out/update/Siphon_${version}_aarch64.app.tar.gz"
cp "$update.sig" "$out/update/Siphon_${version}_aarch64.app.tar.gz.sig"
cp "$installer" "$out/installer/"

args=(--server "$SERVER" --app "$APP" --version "$version" --channel "$channel"
  --os macos --arch arm64 --dir "$out")
[ -z "$notes" ] || args+=(--notes "$notes")
[ "$publish" -eq 0 ] || args+=(--publish)
exec bash scripts/publish.sh "${args[@]}"
