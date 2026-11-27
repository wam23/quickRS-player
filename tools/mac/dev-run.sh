#!/usr/bin/env bash
# Build and launch quickRS from the working tree, to try a change now instead of waiting for the universal release
# build (tools/mac/bundle.sh).
#
#   tools/mac/dev-run.sh                 fast profile, launched inside a small .app (the microphone works)
#   tools/mac/dev-run.sh --debug         cargo's dev profile: the quickest rebuild, but a slow UI
#   tools/mac/dev-run.sh --test          run qrs-app's tests first, then launch
#   tools/mac/dev-run.sh --no-app        run the bare binary: fastest, but macOS gives it no microphone (see below)
#   tools/mac/dev-run.sh --gallery       anything else goes to quickRS itself (--gallery, --silent, --screenshots DIR)
#   tools/mac/dev-run.sh -- --help       after -- everything is quickRS's, even a flag the script knows
#
# macOS grants the microphone to a bundle, and a bare binary inherits the microphone permission of what started it:
# started from a terminal it borrows that terminal's, so a run from VS Code gets silence. The script therefore copies
# target/<profile>/quickrs into target/dev-app/quickRS-dev.app, ad-hoc signs it (as the release does) and launches it
# through LaunchServices. A rebuild changes that ad-hoc signature, so macOS may ask for the microphone again; the row
# in System Settings is "quickRS", separate from the installed application.
#
# The first fast-profile run compiles the dependencies once (a few minutes on an M-series Mac); after that a run
# rebuilds only what changed and starts in a second or two.
set -euo pipefail
cd "$(dirname "$0")/../.."
root="$(pwd)"

usage() {
    sed -n '2,19p' "$0" | sed 's/^# \{0,1\}//'
}

profile=fast
run_tests=0
bundle=1
app_args=()
while [ $# -gt 0 ]; do
    case "$1" in
    --debug) profile=dev ;;
    --app) bundle=1 ;;
    --no-app) bundle=0 ;;
    --test) run_tests=1 ;;
    -h | --help)
        usage
        exit 0
        ;;
    --)
        shift
        app_args=("$@")
        break
        ;;
    *) app_args+=("$1") ;;
    esac
    shift
done

# Use the rustup toolchain's rustc rather than an unrelated install (the rule tools/mac/bundle.sh follows).
if command -v rustup >/dev/null 2>&1; then
    export PATH="$(dirname "$(rustup which cargo)"):$PATH"
fi

# bindgen (signalsmith-stretch's C++ binding) needs libclang: find it once so a clean build works without the
# `export LIBCLANG_PATH` from docs/BUILDING-macOS.md.
if [ -z "${LIBCLANG_PATH:-}" ]; then
    candidates=()
    dev="$(xcode-select -p 2>/dev/null || true)"
    [ -n "$dev" ] && candidates+=("$dev/usr/lib")
    candidates+=(/Library/Developer/CommandLineTools/usr/lib)
    llvm="$(brew --prefix llvm 2>/dev/null || true)"
    [ -n "$llvm" ] && candidates+=("$llvm/lib")
    for d in "${candidates[@]}"; do
        if [ -f "$d/libclang.dylib" ]; then
            export LIBCLANG_PATH="$d"
            break
        fi
    done
fi

if [ "$run_tests" = 1 ]; then
    cargo test -p qrs-app
fi

echo "quickRS from src ($profile profile)"
if [ "$bundle" = 0 ]; then
    exec cargo run --profile "$profile" -p qrs-app -- ${app_args[@]+"${app_args[@]}"}
fi

cargo build --profile "$profile" -p qrs-app

target="${CARGO_TARGET_DIR:-target}"
bin_dir="$target/$([ "$profile" = dev ] && echo debug || echo "$profile")"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app="$target/dev-app/quickRS-dev.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin_dir/quickrs" "$app/Contents/MacOS/quickrs"
if [ -f assets/icons/rsplay.icns ]; then
    cp assets/icons/rsplay.icns "$app/Contents/Resources/rsplay.icns"
fi

cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>quickRS dev</string>
  <key>CFBundleDisplayName</key><string>quickRS dev</string>
  <key>CFBundleIdentifier</key><string>io.github.arpan2711.quickrs.dev</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleExecutable</key><string>quickrs</string>
  <key>CFBundleIconFile</key><string>rsplay</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.music</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>quickRS listens to your guitar (an audio interface, a Real Tone Cable or the microphone) to hear the notes you play.</string>
</dict>
</plist>
EOF
codesign --force --sign - --timestamp=none "$app"

# Launch through LaunchServices, so the app is its own subject for the microphone permission rather than VS Code or
# Terminal; keep its console output.
log="$target/dev-app/run.log"
: > "$log"
status=0
open -n -W --stdout "$log" --stderr "$log" "$app" --args ${app_args[@]+"${app_args[@]}"} || status=$?
[ -s "$log" ] && cat "$log"
exit "$status"
