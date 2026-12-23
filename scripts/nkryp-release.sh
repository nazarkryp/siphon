#!/usr/bin/env bash
# Uploads the files of a desktop app release to the NKryp admin, and publishes the release.
# Needs bash, curl and jq. The API key is in the environment variable NKRYP_API_KEY.
#
# Usage:
#   nkryp-release.sh --product SLUG --version X.Y.Z --dir DIR [--notes FILE] [--publish] [--server URL]
#
# DIR has one folder for each OS and arch: windows-x64, windows-arm64, linux-x64, linux-arm64, macos-x64, macos-arm64,
# macos-universal. Each of these folders has:
#   update/<file>       a file for the updater
#   update/<file>.sig   its signature (required)
#   installer/<file>    a file for the download page and the latest URL

set -uo pipefail

# Git Bash on Windows changes a value that starts with '/' to a Windows path. A signature can start with '/'.
export MSYS2_ARG_CONV_EXCL='signature='

fail() { echo "error: $*" >&2; exit 1; }

usage() {
  cat >&2 <<'USAGE'
Usage: nkryp-release.sh --product SLUG --version X.Y.Z --dir DIR [--notes FILE] [--publish] [--server URL]
The API key must be in the environment variable NKRYP_API_KEY.
USAGE
}

server="https://admin.nkryp.dev" product="" version="" notes="" dir="" publish=0

while [ $# -gt 0 ]; do
  case "$1" in
    --server|--product|--version|--notes|--dir)
      [ $# -ge 2 ] || { usage; fail "option $1 needs a value."; }
      case "$1" in
        --server) server="$2" ;;
        --product) product="$2" ;;
        --version) version="$2" ;;
        --notes) notes="$2" ;;
        --dir) dir="$2" ;;
      esac
      shift 2 ;;
    --publish) publish=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) usage; fail "unknown option: $1" ;;
  esac
done

# --- Check the input. A run that stops here changes nothing.
command -v curl >/dev/null 2>&1 || fail "curl is not installed."
command -v jq >/dev/null 2>&1 || fail "jq is not installed."
[ -n "${NKRYP_API_KEY:-}" ] || fail "the environment variable NKRYP_API_KEY is empty."

missing=""
for n in product version dir; do
  [ -n "${!n}" ] || missing="$missing --$n"
done
[ -z "$missing" ] || { usage; fail "missing option(s):$missing"; }

[[ "$product" =~ ^[a-z0-9-]{1,50}$ ]] || fail "--product must be the slug: a-z, 0-9 and '-', at most 50 characters."
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]] ||
  fail "--version must be a SemVer version without 'v' and without build metadata, for example 1.2.0 or 1.2.0-beta.1."
[ -d "$dir" ] || fail "folder not found: $dir"
[ -z "$notes" ] || [ -f "$notes" ] || fail "notes file not found: $notes"

server="${server%/}"
base="$server/v1/products/$product/releases"

# --- Collect the files.
kinds=() oses=() archs=() paths=()

add() { kinds+=("$1"); oses+=("$2"); archs+=("$3"); paths+=("$4"); }

check_name() {
  [[ "$(basename "$1")" =~ ^[A-Za-z0-9][A-Za-z0-9._-]{0,199}$ ]] ||
    fail "bad file name: $1. Use A-Z, a-z, 0-9, '.', '_' and '-', at most 200 characters, and start with a letter or a digit."
}

for folder in "$dir"/*; do
  [ -e "$folder" ] || continue
  target="$(basename "$folder")"
  [ -d "$folder" ] || fail "not a folder: $folder. $dir holds only the folders <os>-<arch>."
  case "$target" in
    windows-x64|windows-arm64|linux-x64|linux-arm64|macos-x64|macos-arm64|macos-universal) ;;
    *) fail "bad folder name: $folder. Use windows-x64, windows-arm64, linux-x64, linux-arm64, macos-x64, macos-arm64 or macos-universal." ;;
  esac
  os="${target%%-*}" arch="${target#*-}"
  for entry in "$folder"/*; do
    [ -e "$entry" ] || continue
    case "$(basename "$entry")" in
      update|installer) [ -d "$entry" ] || fail "not a folder: $entry" ;;
      *) fail "unexpected entry: $entry. The folder $target holds only update/ and installer/." ;;
    esac
  done
  for f in "$folder"/update/*; do
    [ -f "$f" ] || continue
    case "$f" in *.sig) [ -f "${f%.sig}" ] || fail "signature without its file: $f"; continue ;; esac
    check_name "$f"
    [ -s "$f.sig" ] || fail "signature file not found or empty: $f.sig"
    add update "$os" "$arch" "$f"
  done
  for f in "$folder"/installer/*; do
    [ -f "$f" ] || continue
    case "$f" in *.sig) continue ;; esac
    check_name "$f"
    add installer "$os" "$arch" "$f"
  done
done
[ ${#paths[@]} -gt 0 ] || fail "no files found in $dir/<os>-<arch>/update or $dir/<os>-<arch>/installer."

# --- One API call. Sets STATUS and writes the answer to BODY. curl reads the key from stdin, so the key does not show
# in the process list.
BODY="$(mktemp)"
trap 'rm -f "$BODY"' EXIT
STATUS=""

call() {
  local method="$1" url="$2"
  shift 2
  STATUS="$(printf 'header = "Authorization: Bearer %s"\n' "$NKRYP_API_KEY" |
    curl -sS -K - -X "$method" -o "$BODY" -w '%{http_code}' "$@" "$url")" ||
    fail "curl could not reach $url"
}

# Prints the error name (type) and the message (detail) of the ProblemDetails answer, or the raw answer.
report_error() {
  local detail
  detail="$(jq -r '[.type, (.detail // .title)] | map(select(. != null)) | join(": ")' "$BODY" 2>/dev/null)"
  [ -n "$detail" ] || detail="$(head -c 2000 "$BODY")"
  echo "error: $1 failed. Status $STATUS. $detail" >&2
  jq -c '.errors // empty' "$BODY" 2>/dev/null >&2
  exit 1
}

# --- 1. Create the draft. A draft of an earlier run gets the files again.
if [ -n "$notes" ]; then
  json="$(jq -n --arg version "$version" --rawfile notes "$notes" '{version: $version, notes: $notes}')" ||
    fail "could not read the notes file: $notes"
else
  json="$(jq -n --arg version "$version" '{version: $version, notes: null}')"
fi

echo "Creating the draft $version of $product ..."
call POST "$base" -H 'Content-Type: application/json' --data-binary "$json"
case "$STATUS" in
  201) echo "  draft created." ;;
  409)
    [ "$(jq -r '.type // empty' "$BODY" 2>/dev/null)" = "ReleaseExists" ] || report_error "create draft"
    echo "  the release $version exists. The files go to it. A published release refuses them." ;;
  *) report_error "create draft" ;;
esac

# --- 2. Upload the files. An update file replaces the update file of the same OS and arch.
for i in "${!paths[@]}"; do
  kind="${kinds[$i]}" path="${paths[$i]}"
  name="$(basename "$path")"
  args=(-F "file=@\"$path\";filename=\"$name\"" --form-string "kind=$kind"
    --form-string "os=${oses[$i]}" --form-string "arch=${archs[$i]}")
  if [ "$kind" = update ]; then
    signature="$(tr -d '\r' < "$path.sig")"
    signature="${signature%"${signature##*[![:space:]]}"}"
    [ -n "$signature" ] || fail "signature file is empty: $path.sig"
    args+=(--form-string "signature=$signature")
  fi
  echo "Uploading $kind ${oses[$i]}-${archs[$i]}: $name ..."
  call POST "$base/$version/files" "${args[@]}"
  [ "$STATUS" = 201 ] || report_error "upload of $name"
  echo "  done: $(jq -r '"\(.size) bytes, sha512 \(.sha512[0:16])..."' "$BODY" 2>/dev/null)"
done

# --- 3. Publish.
if [ "$publish" -eq 1 ]; then
  echo "Publishing $version ..."
  call POST "$base/$version/publish"
  [ "$STATUS" = 200 ] || report_error "publish"
  echo "  published. $(jq -r 'if (.liveOn | length) > 0 then "Live on: " + (.liveOn | join(", ")) + "." else "Promote it to stable in the admin." end' "$BODY" 2>/dev/null)"
else
  echo "The release $version stays a draft. Run the script with --publish to publish it."
fi
