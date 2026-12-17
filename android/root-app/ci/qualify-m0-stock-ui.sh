#!/usr/bin/env bash
# Actual standalone APK presentation in an exclusively owned stock guest.
set -euo pipefail
if [[ "${1:-}" != --inside ]]; then
    test "${GITHUB_ACTIONS:?}" = true
    test "${RUNNER_ENVIRONMENT:?}" = github-hosted
    test "${GITHUB_REF:?}" = refs/heads/experiment/m0-android-root-port
    test "$(git rev-parse HEAD)" = "${GITHUB_SHA:?}"
    sdk="${ANDROID_HOME:?}"
    workspace="$(pwd -P)"
    state="$(mktemp -d "${RUNNER_TEMP:?}/h3045-ui.XXXXXXXX")"
    sdkpath="$(realpath "$sdk")"
    apk="$(realpath "${1:?exact APK}")"
    out="$(realpath -m "${2:?receipt folder}")"
    mkdir -p "$out"
    exec sudo -n unshare -n bash "$workspace/$0" --inside "$sdkpath" "${JAVA_HOME:?}" "$workspace" "$state" "$apk" "$out" "$GITHUB_SHA"
fi
shift
sdk=$1; export JAVA_HOME="$2"; repo=$3; state=$4; apk=$5; out=$6; source=$7
test "$(ip -o link show | wc -l)" -eq 1
ip link set dev lo up
mkdir -p "$state/home" "$state/avd"
export HOME="$state/home" ANDROID_AVD_HOME="$state/avd" ANDROID_EMULATOR_HOME="$state/home"
export ANDROID_SDK_ROOT="$sdk" ANDROID_HOME="$sdk" PATH="$JAVA_HOME/bin:$sdk/platform-tools:/usr/bin:/bin"
export ANDROID_ADB_SERVER_PORT=5065 ADB_SERVER_SOCKET=tcp:127.0.0.1:5065
printf 'no\n' | "$sdk/cmdline-tools/latest/bin/avdmanager" create avd -n wbd-ui-h3045 -k 'system-images;android-35;default;x86_64' >"$state/create.log"
cat >>"$state/avd/wbd-ui-h3045.avd/config.ini" <<'EOF'
hw.lcd.width=720
hw.lcd.height=1280
hw.lcd.density=320
EOF
env -u ADB_SERVER_SOCKET adb -P 5065 start-server >/dev/null
"$sdk/emulator/emulator" -avd wbd-ui-h3045 -port 5566 -memory 1536 -cores 2 \
    -no-window -no-snapshot -no-audio -no-boot-anim -no-metrics -gpu swiftshader_indirect -accel on >"$state/emulator.log" 2>&1 &
emu=$!
cleanup() {
    kill "$emu" 2>/dev/null || true
    wait "$emu" 2>/dev/null || true
    adb kill-server >/dev/null 2>&1 || true
}
trap cleanup EXIT
serial=emulator-5566
for (( i=0; i<80; i++ )); do
    kill -0 "$emu"
    if [[ "$(adb -s "$serial" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]]; then break; fi
    sleep 2
done
test "$(adb -s "$serial" shell getprop sys.boot_completed | tr -d '\r')" = 1
adb -s "$serial" shell wm dismiss-keyguard
adb -s "$serial" shell settings put global window_animation_scale 0
adb -s "$serial" shell settings put global transition_animation_scale 0
adb -s "$serial" shell settings put global animator_duration_scale 0
sha="$(sha256sum "$apk" | cut -d ' ' -f1)"
args=(--source "$source" --apk "$apk" --apk-sha256 "$sha" --build-tools "$sdk/build-tools/35.0.0"
      --serial "$serial" --adb-port 5065)
cd "$repo"
status=0
python3 tools/m0_android_root_ui_only.py "${args[@]}" --receipt "$out/app-dns-menu.json" --managed-dns-menu capable || status=1
python3 tools/m0_android_root_ui_only.py "${args[@]}" --receipt "$out/transport-menu.json" || status=1
exit "$status"
