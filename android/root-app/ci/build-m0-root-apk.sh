#!/usr/bin/env bash
# Exact-source Android APK assembly. No device/permission changes.
set -euo pipefail
repo="$(cd "$(dirname "$0")/../../.." && pwd -P)"
sdk="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-}}"
out="${1:?output APK path required}"
source_sha="${EXPECTED_SOURCE:?full exact Git source required}"
actual="$(git -C "$repo" rev-parse HEAD)"
[[ "$source_sha" =~ ^[a-f0-9]{40}$ && "$source_sha" == "$actual" ]]
git -C "$repo" diff --quiet HEAD -- android/root-app
bt="${WBD_ANDROID_BUILD_TOOLS:-$sdk/build-tools/35.0.0}"
android_jar="$sdk/platforms/android-35/android.jar"
for exe in aapt2 d8 zipalign apksigner; do test -x "$bt/$exe"; done
test -f "$android_jar"
work="$(mktemp -d "${TMPDIR:-/tmp}/wbd-m0-root-apk.XXXXXXXX")"
trap 'rm -rf -- "$work"' EXIT
mkdir -p "$work/classes" "$work/dex" "$work/assets"
package=org.wbdnext.rootclient
version_code=3037
version_name=0.3037-dev
manifest="$repo/android/root-app/AndroidManifest.xml"
mode="${WBD_ANDROID_APK_MODE:-native}"
if [[ "$mode" == ui-only ]]; then
    # No payload, separate package and label. Never an install-over APK.
    sed 's/org.wbdnext.rootclient/org.wbdnext.rootclient.uitest/; s/android:label="WBD"/android:label="WBD UI Test"/; s/android:name=".RootClient/android:name="org.wbdnext.rootclient.RootClient/g' \
        "$manifest" >"$work/ui-manifest.xml"
    manifest="$work/ui-manifest.xml"
    package=org.wbdnext.rootclient.uitest
elif [[ "$mode" == native || "$mode" == diagnostic-native || "$mode" == handoff-native || "$mode" == modes-native ]]; then
    if [[ "$mode" != native ]]; then
        # Separate app identity: never overwrite another debug-signed app,
        # migrate its data, or inherit its root grant.
        package=org.wbdnext.rootclient.diagnostic
        label='WBD Root Diagnostic'
        version_code=3042
        version_name=0.3042-diagnostic
        if [[ "$mode" == handoff-native ]]; then
            package=org.wbdnext.rootclient.handoff
            label='WBD Root Handoff'
            version_code=3043
            version_name=0.3043-handoff
        elif [[ "$mode" == modes-native ]]; then
            package=org.wbdnext.rootclient.modes
            label='WBD Root Modes'
            version_code=3044
            version_name=0.3044-modes
        fi
        sed "s/package=\"org.wbdnext.rootclient\"/package=\"$package\"/; s/android:label=\"WBD\"/android:label=\"$label\"/; s/android:name=\"\.RootClient/android:name=\"org.wbdnext.rootclient.RootClient/g" \
            "$manifest" >"$work/candidate-manifest.xml"
        manifest="$work/candidate-manifest.xml"
    fi
    assets="${WBD_ANDROID_NATIVE_ASSETS:?source-locked native asset directory required}"
    python3 - "$assets" "$source_sha" <<'PY'
import hashlib, json, pathlib, sys
root = pathlib.Path(sys.argv[1])
source = sys.argv[2]
prefixes = [name for name in ("native-arm64", "native-amd64") if (root / name).is_dir()]
assert len(prefixes) == 1, "exactly one Android ABI"
p = root / prefixes[0]
goarch = p.name.removeprefix("native-")
abi = "arm64" if goarch == "arm64" else "x86_64"
m = json.loads((p / "manifest.json").read_text())
assert m["source"] == source and (p / "SOURCE").read_text().strip() == source
assert m["android_abis"] == [abi] and m["go_os"] == "android"
assert goarch == "arm64" or m["release"] is False
for name in (f"wbd-v4-client-{goarch}", f"libwbd_engine-{goarch}.so"):
    digest = hashlib.sha256((p / name).read_bytes()).hexdigest()
    assert digest == m["artifacts"][name]["sha256"], name
required = {"SOURCE","manifest.json",f"wbd-v4-client-{goarch}",f"libwbd_engine-{goarch}.so"}
optional_sets = ({"cn-ipv4-provenance.json","wbd-cn-ipv4.txt"},
                 {"cn-geosite-provenance.json","wbd-cn-geosite-license.txt","wbd-cn-geosite.txt"})
actual = {f.name for f in p.iterdir() if f.is_file() and not f.is_symlink()}
assert required <= actual and actual <= required.union(*optional_sets) and len(actual) == len(list(p.iterdir()))
for optional in optional_sets:
    assert (actual & optional) in (set(), optional), "incomplete optional dataset"
PY
    for prefix in native-arm64 native-amd64; do
        if [[ -d "$assets/$prefix" ]]; then cp -R -- "$assets/$prefix" "$work/assets/"; fi
    done
else
    echo "invalid WBD_ANDROID_APK_MODE" >&2
    exit 2
fi
find "$repo/android/root-app/src" -name '*.java' -type f | sort >"$work/source.list"
javac -encoding UTF-8 --release 8 -classpath "$android_jar" -d "$work/classes" @"$work/source.list"
jar cf "$work/classes.jar" -C "$work/classes" .
"$bt/d8" --lib "$android_jar" --min-api 28 --output "$work/dex" "$work/classes.jar"
"$bt/aapt2" link -I "$android_jar" --manifest "$manifest" --min-sdk-version 28 --target-sdk-version 35 \
    --version-code "$version_code" --version-name "$version_name" -A "$work/assets" -o "$work/base.apk"
(cd "$work/dex" && zip -q "$work/base.apk" classes*.dex)
"$bt/zipalign" -f 4 "$work/base.apk" "$work/aligned.apk"
# Qualification key only; do not replace any product signer or existing device package.
keytool -genkeypair -keystore "$work/test-key.p12" -storetype PKCS12 -alias androiddebugkey \
    -storepass android -keypass android -keyalg RSA -keysize 2048 -validity 3650 \
    -dname 'CN=WBD Android Qualification,O=WBD Next,C=US' >/dev/null 2>&1
mkdir -p "$(dirname "$out")"
"$bt/apksigner" sign --ks "$work/test-key.p12" --ks-pass pass:android --key-pass pass:android \
    --out "$out" "$work/aligned.apk"
"$bt/apksigner" verify --verbose --print-certs "$out"
"$bt/aapt2" dump badging "$out" | grep -F "name='$package'"
printf 'WBD_M0_ANDROID_ROOT_APK source=%s mode=%s package=%s sha256=%s\n' \
    "$source_sha" "$mode" "$package" "$(sha256sum "$out" | awk '{print $1}')"
