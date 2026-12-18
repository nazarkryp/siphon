#!/usr/bin/env bash
# Publish the files of one machine to an App Center release.
# Needs: bash, curl, jq. The API key is in the environment variable APP_CENTER_API_KEY.
#
# Usage:
#   publish.sh --server URL --app SLUG --version X.Y.Z --os windows|macos|linux \
#              --arch x64|arm64|x86|armv7|universal --dir DIR \
#              [--channel stable|beta] [--notes FILE] [--publish]
#
# Folder layout:
#   DIR/update/<file>         a file for the updater
#   DIR/update/<file>.sig     its signature (required)
#   DIR/installer/<file>      a file for the download page (no signature)

set -u

fail() { echo "error: $*" >&2; exit 1; }

usage() {
  cat >&2 <<'USAGE'
Usage: publish.sh --server URL --app SLUG --version X.Y.Z --os OS --arch ARCH --dir DIR
                  [--channel stable|beta] [--notes FILE] [--publish]
The API key must be in the environment variable APP_CENTER_API_KEY.
USAGE
}

server="" app="" version="" channel="stable" notes="" os="" arch="" dir="" publish=0

while [ $# -gt 0 ]; do
  case "$1" in
    --server|--app|--version|--channel|--notes|--os|--arch|--dir)
      [ $# -ge 2 ] || { usage; fail "option $1 needs a value."; }
      case "$1" in
        --server) server="$2" ;;
        --app) app="$2" ;;
        --version) version="$2" ;;
        --channel) channel="$2" ;;
        --notes) notes="$2" ;;
        --os) os="$2" ;;
        --arch) arch="$2" ;;
        --dir) dir="$2" ;;
      esac
      shift 2 ;;
    --publish) publish=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) usage; fail "unknown option: $1" ;;
  esac
done

# --- Check the input.
command -v curl >/dev/null 2>&1 || fail "curl is not installed."
command -v jq >/dev/null 2>&1 || fail "jq is not installed."
[ -n "${APP_CENTER_API_KEY:-}" ] || fail "the environment variable APP_CENTER_API_KEY is empty."

missing=""
for n in server app version os arch dir; do
  [ -n "${!n}" ] || missing="$missing --$n"
done
[ -z "$missing" ] || { usage; fail "missing option(s):$missing"; }

case "$channel" in stable|beta) ;; *) fail "--channel must be stable or beta." ;; esac
case "$os" in windows|macos|linux) ;; *) fail "--os must be windows, macos or linux." ;; esac
case "$arch" in x64|arm64|x86|armv7|universal) ;; *) fail "--arch must be x64, arm64, x86, armv7 or universal." ;; esac
[ "$arch" != "universal" ] || [ "$os" = "macos" ] || fail "--arch universal works only with --os macos."
[ -d "$dir" ] || fail "folder not found: $dir"
[ -z "$notes" ] || [ -f "$notes" ] || fail "notes file not found: $notes"

server="${server%/}"
enc_version="$(jq -rn --arg v "$version" '$v|@uri')"
base="$server/v1/apps/$app/releases"

# --- Collect the files and check the signatures before the first call.
updates=() installers=()
if [ -d "$dir/update" ]; then
  for f in "$dir"/update/*; do
    [ -f "$f" ] || continue
    case "$f" in *.sig) continue ;; esac
    [ -f "$f.sig" ] || fail "signature file not found: $f.sig"
    updates+=("$f")
  done
fi
if [ -d "$dir/installer" ]; then
  for f in "$dir"/installer/*; do
    [ -f "$f" ] || continue
    case "$f" in *.sig) continue ;; esac
    installers+=("$f")
  done
fi
[ $(( ${#updates[@]} + ${#installers[@]} )) -gt 0 ] || fail "no files found in $dir/update or $dir/installer."

# --- One API call. Sets STATUS and BODY (a temp file). The key goes to curl through stdin,
# so it does not show in the process list.
BODY="$(mktemp)"
trap 'rm -f "$BODY"' EXIT
STATUS=""

call() {
  local method="$1" url="$2"
  shift 2
  STATUS="$(printf 'header = "Authorization: Bearer %s"\n' "$APP_CENTER_API_KEY" |
    curl -sS -K - -X "$method" -o "$BODY" -w '%{http_code}' "$@" "$url")" || \
    fail "curl could not reach $url"
}

report_error() {
  local what="$1" detail=""
  detail="$(jq -r '.detail // empty' "$BODY" 2>/dev/null)"
  [ -n "$detail" ] || detail="$(cat "$BODY")"
  echo "error: $what failed. Status $STATUS. ${detail}" >&2
  exit 1
}

# --- 1. Create the draft.
if [ -n "$notes" ]; then
  json="$(jq -n --arg version "$version" --arg channel "$channel" --rawfile notes "$notes" \
    '{version:$version, channel:$channel, notes:$notes}')" || fail "could not build the JSON body."
else
  json="$(jq -n --arg version "$version" --arg channel "$channel" \
    '{version:$version, channel:$channel, notes:""}')" || fail "could not build the JSON body."
fi

echo "Creating release $version ($channel) for $app ..."
call POST "$base" -H 'Content-Type: application/json' --data-binary "$json"
case "$STATUS" in
  201) echo "  draft created." ;;
  409) echo "  release exists already (draft from another machine). Continuing." ;;
  *) report_error "create release" ;;
esac

# --- 2. Upload the files.
upload() {
  local kind="$1" path="$2" name
  name="$(basename "$path")"
  local args=(-F "file=@\"$path\";filename=\"$name\"" --form-string "kind=$kind" \
    --form-string "os=$os" --form-string "arch=$arch")
  if [ "$kind" = "update" ]; then
    local sig
    sig="$(tr -d '\r' < "$path.sig")"
    sig="${sig%"${sig##*[![:space:]]}"}"
    [ -n "$sig" ] || fail "signature file is empty: $path.sig"
    args+=(--form-string "signature=$sig")
  fi
  echo "Uploading $kind: $name ..."
  call POST "$base/$enc_version/artifacts" "${args[@]}"
  [ "$STATUS" = "201" ] || report_error "upload of $name"
  echo "  done. $(jq -r '"size \(.size), sha512 \(.sha512)"' "$BODY" 2>/dev/null)"
}

for f in ${updates[@]+"${updates[@]}"}; do upload update "$f"; done
for f in ${installers[@]+"${installers[@]}"}; do upload installer "$f"; done

# --- 3. Publish.
if [ "$publish" -eq 1 ]; then
  echo "Publishing release $version ..."
  call POST "$base/$enc_version/publish"
  [ "$STATUS" = "200" ] || report_error "publish"
  echo "  published."
else
  echo "Release $version stays a draft. Run the last machine with --publish."
fi
