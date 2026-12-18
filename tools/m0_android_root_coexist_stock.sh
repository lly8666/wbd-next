
#!/usr/bin/env bash
set -euo pipefail
if [[ "${1:-}" != --inside ]]; then
  test "${GITHUB_ACTIONS:?}" = true
  test "${RUNNER_ENVIRONMENT:?}" = github-hosted
  test "${GITHUB_REF:?}" = refs/heads/experiment/m0-android-root-port
  test "${GITHUB_SHA:?}" = "$(git rev-parse HEAD)"
  repo="$(pwd -P)"
  state="$(mktemp -d "${RUNNER_TEMP:?}/h3045-coexist-ui.XXXXXXXX")"
  old="$(realpath "$1")"
  new="$(realpath "$2")"
  proof="$(realpath "$3")"
  out="$(realpath -m "$4")"
  exec sudo -n unshare -n bash "$repo/$0" --inside "$repo" "$state" "${ANDROID_HOME:?}" "${JAVA_HOME:?}" "$old" "$new" "$proof" "$out" "${5:-coinstall}"
fi
shift
repo=$1; state=$2; sdk=$3; export JAVA_HOME=$4; old=$5; new=$6; proof=$7; out=$8; mode=$9
test "$(ip -o link show | wc -l)" -eq 1
ip link set dev lo up
mkdir -p "$state/home" "$state/avd"
export HOME="$state/home" ANDROID_AVD_HOME="$state/avd" ANDROID_EMULATOR_HOME="$state/home"
export ANDROID_HOME="$sdk" ANDROID_SDK_ROOT="$sdk" PATH="$JAVA_HOME/bin:$sdk/platform-tools:/usr/bin:/bin"
export ANDROID_ADB_SERVER_PORT=5065 ADB_SERVER_SOCKET=tcp:127.0.0.1:5065
printf 'no\n' | "$sdk/cmdline-tools/latest/bin/avdmanager" create avd -n wbd-coexist-h3045 \
  -k 'system-images;android-35;default;x86_64' >"$state/create.log"
cat >>"$state/avd/wbd-coexist-h3045.avd/config.ini" <<'EOF'
hw.lcd.width=720
hw.lcd.height=1280
hw.lcd.density=320
EOF
env -u ADB_SERVER_SOCKET adb -P 5065 start-server >/dev/null
"$sdk/emulator/emulator" -avd wbd-coexist-h3045 -port 5566 -memory 1536 -cores 2 \
  -no-window -no-snapshot -no-audio -no-boot-anim -no-metrics -gpu swiftshader_indirect -accel on >"$state/emulator.log" 2>&1 &
emu=$!
cleanup() {
  kill "$emu" 2>/dev/null || true
  wait "$emu" 2>/dev/null || true
  adb kill-server >/dev/null 2>&1 || true
}
trap cleanup EXIT
serial=emulator-5566
for ((i=0; i<80; i++)); do
  kill -0 "$emu"
  if [[ "$(adb -s "$serial" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]]; then break; fi
  sleep 2
done
test "$(adb -s "$serial" shell getprop sys.boot_completed | tr -d '\r')" = 1
adb -s "$serial" shell wm dismiss-keyguard
if [[ "$mode" = dns-settings ]]; then
  sdk_tools="$sdk/build-tools/35.0.0"
  "$sdk_tools/apksigner" verify "$old"
  old_package=org.wbdnext.rootclient.h3045
  new_package=org.wbdnext.rootclient.h3047
  "$sdk_tools/aapt2" dump badging "$old" | grep -F "package: name='$old_package' versionCode='3045'"
  adb -s "$serial" install "$old" >/dev/null
  IFS=' ' read -r sha filename <"$proof"
  test "$filename" = wbd-root-debug.apk
  ui_status=0
  python3 "$repo/tools/m0_android_root_ui_only.py" --apk "$new" --apk-sha256 "$sha" --source \
    82cdbfe83d643d59a9da635aee25fdaca13391fc --build-tools "$sdk_tools" --serial "$serial" \
    --adb-port 5065 --receipt "$out" --managed-dns-persistence || ui_status=$?
  read_app() {
    local app="$1"
    adb -s "$serial" shell cmd package resolve-activity --brief -a android.intent.action.MAIN \
      -c android.intent.category.LAUNCHER "$app" | tr -d '\r' | grep -F "$app/org.wbdnext.rootclient.RootClientActivity" >/dev/null || return 1
    adb -s "$serial" shell cmd package list packages -U "$app" | tr -d '\r' | awk -v r="package:$app" '$1==r {print $2}'
  }
  uid_old="$(read_app "$old_package")"
  uid_new="$(read_app "$new_package")"
  test -n "$uid_old" && test -n "$uid_new" && test "$uid_old" != "$uid_new"
  test "$(adb -s "$serial" shell id -u | tr -d '\r')" = 2000
  jq '. + {coinstall: {status:"PASS",separate_uids:true,both_launchers:true,services_started:false}}' "$out" > "$out.tmp"
  mv "$out.tmp" "$out"
  exit "$ui_status"
else
  python3 "$repo/tools/m0_android_root_coexist_check.py" "$old" "$new" "$proof" "$out" "$serial"
fi
