#!/bin/bash
# Check the zip `make dist` wrote the way its receiver uses it: unpack it, check what is inside, start the app on an
# empty data folder, ask its local server for /health, and keep a picture of the window.
#
#   apps/macos/scripts/test-dist.sh <zip> <output folder> [expected version]
#
# Quit JobTracker first: the app under test serves on the same port. Your data is not touched (temporary data folder).
set -euo pipefail

if [ $# -lt 2 ]; then sed -n '2,8p' "$0"; exit 2; fi
ZIP=$1
OUT=$2
WANT_VERSION=${3:-}
HEALTH=http://127.0.0.1:47831/health

fail() { echo "FAIL  $*" >&2; exit 1; }
ok() { echo "ok    $*"; }

if curl --silent --max-time 2 "$HEALTH" >/dev/null; then fail "something already serves on port 47831: quit JobTracker first"; fi

mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
TMP=$(mktemp -d)
PID=
cleanup() {
    if [ -n "$PID" ]; then kill "$PID" 2>/dev/null || true; wait "$PID" 2>/dev/null || true; fi
    rm -rf "$TMP"
}
trap cleanup EXIT

ditto -x -k "$ZIP" "$TMP/app"
APP="$TMP/app/JobTracker.app"
[ -d "$APP" ] || fail "no JobTracker.app in $ZIP"
codesign --verify --deep --strict "$APP" || fail "the signature does not verify after unpacking"
ok "signature"
"$APP/Contents/Helpers/tectonic" --version >/dev/null || fail "the bundled Tectonic does not run"
ok "bundled Tectonic runs"
[ -d "$APP/Contents/Resources/plugin/.claude-plugin" ] || fail "the Claude Code plugin is missing"
[ -f "$APP/Contents/Resources/extension/manifest.json" ] || fail "the browser extension is missing"
ok "plugin and extension"
VERSION=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$APP/Contents/Info.plist")
if [ -n "$WANT_VERSION" ] && [ "$VERSION" != "$WANT_VERSION" ]; then fail "version $VERSION, expected $WANT_VERSION"; fi
ok "version $VERSION"

PNG="$OUT/get-started.png"
rm -f "$PNG"
JOBTRACKER_DATA_DIR="$TMP/data" JOBTRACKER_SNAPSHOT="$PNG" JOBTRACKER_SNAPSHOT_DELAY=8 \
    "$APP/Contents/MacOS/JobTracker" >"$OUT/app.log" 2>&1 &
PID=$!

# Poll for something, giving up when the app exits or after 60 seconds.
wait_for() {
    local what=$1
    shift
    for _ in $(seq 60); do
        if "$@"; then ok "$what"; return; fi
        kill -0 "$PID" 2>/dev/null || { cat "$OUT/app.log" >&2; fail "the app quit before: $what"; }
        sleep 1
    done
    cat "$OUT/app.log" >&2
    fail "not within 60 seconds: $what"
}
healthy() { curl --silent --fail --max-time 2 "$HEALTH" >/dev/null; }
wait_for "the local server answers" healthy
wait_for "window picture in $PNG" test -s "$PNG"
[ -f "$TMP/data/jobtracker.sqlite3" ] || fail "the app did not create its database in the data folder"
ok "database created"
echo "dist test passed"
