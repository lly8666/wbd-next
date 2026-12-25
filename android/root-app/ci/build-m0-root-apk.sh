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
native_source="${WBD_ANDROID_REPLAY_NATIVE_SOURCE:-$source_sha}"
app_trace="${WBD_ANDROID_APP_TRACE_BUILD:-0}"
system_dns_build="${WBD_ANDROID_SYSTEM_DNS_BUILD:-0}"
root_system_build="${WBD_ANDROID_ROOT_SYSTEM_BUILD:-0}"
[[ "$root_system_build" == 0 || ( "$root_system_build" == 1 && "$system_dns_build" == 1 ) ]]
[[ "$system_dns_build" == 0 || ( "$system_dns_build" == 1 && "$app_trace" == 1 ) ]]
[[ "$app_trace" == 0 || ( "$app_trace" == 1 && "$mode" == ipv6-cellular-l3-native ) ]]
if [[ "$native_source" != "$source_sha" ]]; then
    # An APK-only correction keeps the tested native binary and its own
    # source identity. Refuse replay if any native build input changed.
    [[ "$mode" == ipv6-cellular-l3-native && ( "${WBD_ANDROID_DNS_MENU_BUILD:-0}" == 1 || "$app_trace" == 1 ) ]]
    [[ "$native_source" =~ ^[a-f0-9]{40}$ ]]
    git -C "$repo" merge-base --is-ancestor "$native_source" "$source_sha"
    git -C "$repo" diff --quiet "$native_source" "$source_sha" -- \
        crates r0 Cargo.toml Cargo.lock rust-toolchain rust-toolchain.toml .cargo \
        android/root-app/policy tools/m0_android_root_native_build.sh tools/m0_install_public_faketcp.py \
        ':(exclude,glob)r0/**/*_test.go'
fi
managed_dns_required=0
if [[ "$mode" == ipv6-cellular-l3-native || ( "${WBD_ANDROID_ENABLE_MANAGED_DNS:-0}" == 1 && "$mode" != ui-only ) ]]; then
    managed_dns_required=1
fi
if [[ "$mode" == ui-only ]]; then
    # No payload, separate package and label. Never an install-over APK.
    sed 's/package="org.wbdnext.rootclient"/package="org.wbdnext.rootclient.uitest"/; s/android:label="WBD"/android:label="WBD UI Test"/; s/android:authorities="org.wbdnext.rootclient.apptrace"/android:authorities="org.wbdnext.rootclient.uitest.apptrace"/' \
        "$manifest" >"$work/ui-manifest.xml"
    manifest="$work/ui-manifest.xml"
    package=org.wbdnext.rootclient.uitest
elif [[ "$mode" == native || "$mode" == diagnostic-native || "$mode" == handoff-native || "$mode" == modes-native || "$mode" == policy-native || "$mode" == dns-policy-native || "$mode" == dns-ipv4-native || ( "$mode" == ipv6-privacy-native || "$mode" == ipv6-startup-native || "$mode" == ipv6-system-aaaa-native || "$mode" == ipv6-native-diagnostic || "$mode" == ipv6-cellular-l3-native ) ]]; then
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
        elif [[ "$mode" == modes-native || "$mode" == policy-native ]]; then
            package=org.wbdnext.rootclient.modes
            label='WBD Root'
            version_code=3044
            version_name=0.3044
            if [[ "$mode" == policy-native ]]; then
                version_code=3045
                version_name=0.3045
            fi
        elif [[ "$mode" == dns-policy-native ]]; then
            package=org.wbdnext.rootclient.h3047
            label='WBD Root 0.3047'
            version_code=3047
            version_name=0.3047
        elif [[ "$mode" == dns-ipv4-native ]]; then
            package=org.wbdnext.rootclient.h3048
            label='WBD Root 0.3048'
            version_code=3048
            version_name=0.3048
        elif [[ "$mode" == ipv6-privacy-native ]]; then
            package=org.wbdnext.rootclient.h3049
            label="WBD Root 0.3049"
            version_code=3049
            version_name=0.3049
        elif [[ "$mode" == ipv6-startup-native ]]; then
            package=org.wbdnext.rootclient.h3050
            label="WBD Root 0.3050"
            version_code=3050
            version_name=0.3050
        elif [[ "$mode" == ipv6-system-aaaa-native ]]; then
            package=org.wbdnext.rootclient.h3051
            label="WBD Root 0.3051"
            version_code=3051
            version_name=0.3051
        elif [[ "$mode" == ipv6-native-diagnostic ]]; then
            package=org.wbdnext.rootclient.h3052
            label="WBD Root 0.3052"
            version_code=3052
            version_name=0.3052
        elif [[ "$mode" == ipv6-cellular-l3-native ]]; then
            package=org.wbdnext.rootclient.h3053
            label="WBD Root 0.3053"
            version_code=3053
            version_name=0.3053
            if [[ "$root_system_build" == 1 ]]; then
                package=org.wbdnext.rootclient.h3090tun
                label='WBD Root 0.3090 TUN Test'
                version_code=3090
                version_name=0.3090-tun
                if [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 26 ]]; then
                    package="org.wbdnext.rootclient.h3125rxaux"
                    label="WBD 0.3216"
                    version_code=3216
                    version_name=0.3216
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 25 ]]; then
                    package=org.wbdnext.rootclient.h3125rxaux
                    label="WBD 0.3148"
                    version_code=3148
                    version_name=0.3148
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 24 ]]; then
                    package=org.wbdnext.rootclient.h3125rxaux
                    label="WBD 0.3147"
                    version_code=3147
                    version_name=0.3147
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 23 ]]; then
                    package=org.wbdnext.rootclient.h3125rxaux
                    label="WBD 0.3125 收包修复"
                    version_code=3125
                    version_name=0.3125
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 22 ]]; then
                    package=org.wbdnext.rootclient.h3124rxfields
                    label="WBD 0.3124 收包明细"
                    version_code=3124
                    version_name=0.3124
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 21 ]]; then
                    package=org.wbdnext.rootclient.h3123rxdiag
                    label="WBD 0.3123 收包诊断"
                    version_code=3123
                    version_name=0.3123
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 20 ]]; then
                    package=org.wbdnext.rootclient.h3122network
                    label="WBD 0.3122"
                    version_code=3122
                    version_name=0.3122
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 19 ]]; then
                    package=org.wbdnext.rootclient.h3121ipv6diag
                    label="WBD 0.3121 IPv6诊断"
                    version_code=3121
                    version_name=0.3121
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 18 ]]; then
                    package=org.wbdnext.rootclient.h3120ipv6diag
                    label="WBD 0.3120 IPv6诊断"
                    version_code=3120
                    version_name=0.3120
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 17 ]]; then
                    package=org.wbdnext.rootclient.h3118dnsreply
                    label="WBD 0.3118"
                    version_code=3118
                    version_name=0.3118
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 16 ]]; then
                    package=org.wbdnext.rootclient.h3117v6
                    label="WBD 0.3117"
                    version_code=3117
                    version_name=0.3117
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 15 ]]; then
                    package=org.wbdnext.rootclient.h3112tx
                    label="WBD 0.3112"
                    version_code=3112
                    version_name=0.3112
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 14 ]]; then
                    package=org.wbdnext.rootclient.h3108compat
                    label="WBD 0.3108"
                    version_code=3108
                    version_name=0.3108
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 13 ]]; then
                    package=org.wbdnext.rootclient.h3107sharecone
                    label="WBD 0.3107"
                    version_code=3107
                    version_name=0.3107
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 12 ]]; then
                    package=org.wbdnext.rootclient.h3106performance
                    label="WBD 0.3106"
                    version_code=3106
                    version_name=0.3106
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 11 ]]; then
                    package=org.wbdnext.rootclient.h3105dnsreturn
                    label='WBD Root 0.3105'
                    version_code=3105
                    version_name=0.3105
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 10 ]]; then
                    package=org.wbdnext.rootclient.h3104portfix
                    label='WBD Root 0.3104'
                    version_code=3104
                    version_name=0.3104
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 9 ]]; then
                    package=org.wbdnext.rootclient.h3103sharefix
                    label='WBD Root 0.3103'
                    version_code=3103
                    version_name=0.3103
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 8 ]]; then
                    package=org.wbdnext.rootclient.h3102sharetrace
                    label='WBD Root 0.3102 共享定位'
                    version_code=3102
                    version_name=0.3102
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 7 ]]; then
                    package=org.wbdnext.rootclient.h3101tether
                    label='WBD Root 0.3101'
                    version_code=3101
                    version_name=0.3101
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 6 ]]; then
                    package=org.wbdnext.rootclient.h3100tether
                    label='WBD Root 0.3100 热点诊断'
                    version_code=3100
                    version_name=0.3100
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 5 ]]; then
                    package=org.wbdnext.rootclient.h3099tether
                    label='WBD Root 0.3099'
                    version_code=3099
                    version_name=0.3099
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 4 ]]; then
                    package=org.wbdnext.rootclient.h3098tether
                    label='WBD Root 0.3098'
                    version_code=3098
                    version_name=0.3098
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 3 ]]; then
                    package=org.wbdnext.rootclient.h3097tether
                    label='WBD Root 0.3097'
                    version_code=3097
                    version_name=0.3097
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 2 ]]; then
                    package=org.wbdnext.rootclient.h3096tether
                    label='WBD Root 0.3096'
                    version_code=3096
                    version_name=0.3096
                elif [[ "${WBD_ANDROID_TETHER_BUILD:-0}" == 1 ]]; then
                    package=org.wbdnext.rootclient.h3095tether
                    label='WBD Root 0.3095'
                    version_code=3095
                    version_name=0.3095
                fi
            elif [[ "$system_dns_build" == 1 ]]; then
                package=org.wbdnext.rootclient.h3089dns
                label='WBD Root 0.3089 DNS Test'
                version_code=3089
                version_name=0.3089-dns
            elif [[ "$app_trace" == 1 ]]; then
                package=org.wbdnext.rootclient.h3088trace
                label='WBD Root 0.3088 App Trace'
                version_code=3088
                version_name=0.3088-apptrace
            elif [[ "${WBD_ANDROID_FAMILY_BUILD:-0}" == 4 ]]; then
                package=org.wbdnext.rootclient.h3084qual
                label="WBD Root 0.3084 Test"
                version_code=3084
                version_name=0.3084
            elif [[ "${WBD_ANDROID_FAMILY_BUILD:-0}" == 3 ]]; then
                package=org.wbdnext.rootclient.h3083qual
                label="WBD Root 0.3083 Test"
                version_code=3083
                version_name=0.3083
            elif [[ "${WBD_ANDROID_FAMILY_BUILD:-0}" == 2 ]]; then
                package=org.wbdnext.rootclient.h3082qual
                label="WBD Root 0.3082 Test"
                version_code=3082
                version_name=0.3082
            elif [[ "${WBD_ANDROID_FAMILY_BUILD:-0}" == 1 ]]; then
                package=org.wbdnext.rootclient.h3080qual
                label="WBD Root 0.3080 Test"
                version_code=3080
                version_name=0.3080
            elif [[ "${WBD_ANDROID_DNS_MENU_BUILD:-0}" == 1 ]]; then
                package=org.wbdnext.rootclient.h3078qual
                label="WBD Root 0.3078 Test"
                version_code=3078
                version_name=0.3078
            elif [[ "${WBD_ANDROID_DNS_RETIRE_BUILD:-0}" == 1 ]]; then
                package=org.wbdnext.rootclient.h3077qual
                label="WBD Root 0.3077 Test"
                version_code=3077
                version_name=0.3077
            elif [[ "${WBD_ANDROID_SCOPE_BUILD:-0}" == 1 ]]; then
                package=org.wbdnext.rootclient.h3076qual
                label="WBD Root 0.3076 Test"
                version_code=3076
                version_name=0.3076
            elif [[ "${WBD_ANDROID_QUALIFICATION_COEXIST:-0}" == 1 ]]; then
                package=org.wbdnext.rootclient.h3075qual
                label="WBD Root 0.3075 Test"
                version_code=3075
                version_name=0.3075
            fi
        fi
        sed "s/package=\"org.wbdnext.rootclient\"/package=\"$package\"/; s/android:label=\"WBD\"/android:label=\"$label\"/; s/android:authorities=\"org.wbdnext.rootclient.apptrace\"/android:authorities=\"$package.apptrace\"/" \
            "$manifest" >"$work/candidate-manifest.xml"
        manifest="$work/candidate-manifest.xml"
    fi
    assets="${WBD_ANDROID_NATIVE_ASSETS:?source-locked native asset directory required}"
    python3 - "$assets" "$native_source" <<'PY'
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
    if [[ "$app_trace" == 1 ]]; then
        helper="${WBD_ANDROID_APP_TRACE_HELPER:?compiled Android trace helper required}"
        test -f "$helper"
        if [[ -d "$assets/native-arm64" ]]; then abi=arm64-v8a; else abi=x86_64; fi
        mkdir -p "$work/lib/$abi"
        cp "$helper" "$work/lib/$abi/libwbd_apptrace.so"
        printf '%s\n' "$source_sha" > "$work/assets/apptrace-source"
    fi
    for prefix in native-arm64 native-amd64; do
        if [[ -d "$assets/$prefix" ]]; then cp -R -- "$assets/$prefix" "$work/assets/"; fi
    done
    if [[ "$mode" == policy-native || "$mode" == dns-policy-native || "$mode" == dns-ipv4-native || ( "$mode" == ipv6-privacy-native || "$mode" == ipv6-startup-native || "$mode" == ipv6-system-aaaa-native || "$mode" == ipv6-native-diagnostic || "$mode" == ipv6-cellular-l3-native ) ]]; then
        python3 - "$repo/android/root-app/policy" "$work/assets" <<'PY'
import hashlib, json, pathlib, shutil, sys
policy, assets = map(pathlib.Path, sys.argv[1:])
[prefix] = [p for p in assets.iterdir() if p.name in ("native-arm64", "native-amd64")]
for body, meta, digest, addendum in (
    ("wbd-cn-ipv4.txt", "cn-ipv4-provenance.json", "cidr_sha256", ()),
    ("wbd-cn-geosite.txt", "cn-geosite-provenance.json", "text_sha256", ("wbd-cn-geosite-license.txt",)),
):
    expected = json.loads((policy / meta).read_text(encoding="utf-8"))[digest]
    if hashlib.sha256((policy / body).read_bytes()).hexdigest() != expected:
        raise ValueError(f"signed Android DNS/IP snapshot mismatch: {body}")
    for name in (body, meta, *addendum):
        dest = prefix / name
        if dest.exists() and dest.read_bytes() != (policy / name).read_bytes():
            raise ValueError(f"conflicting APK policy asset: {name}")
        shutil.copyfile(policy / name, dest)
PY
        if [[ "$managed_dns_required" == 1 ]]; then
            for prefix in "$work/assets"/native-*; do
                printf '%s\n' ipv4-owned-dns-v1 > "$prefix/managed-dns-policy-v1"
            done
        fi
    fi
else
    echo "invalid WBD_ANDROID_APK_MODE" >&2
    exit 2
fi
find "$repo/android/root-app/src" -name '*.java' -type f | sort >"$work/source.list"
javac -encoding UTF-8 --release 8 -classpath "$android_jar" -d "$work/classes" @"$work/source.list"
if [[ "$version_code" == 3075 || "$version_code" == 3076 || "$version_code" == 3077 || "$version_code" == 3078 || "$version_code" == 3080 || "$version_code" == 3082 || "$version_code" == 3083 || "$version_code" == 3084 || "$version_code" == 3088 || "$version_code" == 3089 || "$version_code" == 3090 || "$version_code" == 3095 || "$version_code" == 3096 || "$version_code" == 3097 || "$version_code" == 3098 || "$version_code" == 3099 || "$version_code" == 3100 || "$version_code" == 3101 || "$version_code" == 3102 || "$version_code" == 3103 || "$version_code" == 3104 || "$version_code" == 3105 || "$version_code" == 3106 || "$version_code" == 3107 || "$version_code" == 3108 || "$version_code" == 3112 || "$version_code" == 3117 || "$version_code" == 3118 || "$version_code" == 3120 || "$version_code" == 3121 || "$version_code" == 3122 || "$version_code" == 3123 || "$version_code" == 3124 || "$version_code" == 3125 || "$version_code" == 3147 || "$version_code" == 3148 || "$version_code" == 3216 ]]; then
    mkdir -p "$work/host-tests"
    javac -encoding UTF-8 --release 8 -cp "$work/classes:$android_jar" -d "$work/host-tests" \
        "$repo"/android/root-app/ci/{RootCellular,RootPostauthStage,NetworkScopeGate,RootM0ConnectionOptions}Test.java
    for t in RootCellularTest RootPostauthStageTest NetworkScopeGateTest RootM0ConnectionOptionsTest; do
        java -cp "$work/classes:$work/host-tests:$android_jar" "org.wbdnext.rootclient.$t"
    done
    if [[ "$version_code" == 3076 || "$version_code" == 3077 || "$version_code" == 3078 || "$version_code" == 3080 || "$version_code" == 3082 || "$version_code" == 3083 || "$version_code" == 3084 || "$version_code" == 3088 || "$version_code" == 3089 || "$version_code" == 3090 || "$version_code" == 3095 || "$version_code" == 3096 || "$version_code" == 3097 || "$version_code" == 3098 || "$version_code" == 3099 || "$version_code" == 3100 || "$version_code" == 3101 || "$version_code" == 3102 || "$version_code" == 3103 || "$version_code" == 3104 || "$version_code" == 3105 || "$version_code" == 3106 || "$version_code" == 3107 || "$version_code" == 3108 || "$version_code" == 3112 || "$version_code" == 3117 || "$version_code" == 3118 || "$version_code" == 3120 || "$version_code" == 3121 || "$version_code" == 3122 || "$version_code" == 3123 || "$version_code" == 3124 || "$version_code" == 3125 || "$version_code" == 3147 || "$version_code" == 3148 || "$version_code" == 3216 ]]; then
        javac -encoding UTF-8 --release 8 -cp "$work/classes:$android_jar" -d "$work/host-tests" \
            "$repo/android/root-app/ci/RootRouteScopeTest.java"
        java -cp "$work/classes:$work/host-tests:$android_jar" org.wbdnext.rootclient.RootRouteScopeTest
    fi
fi
if [[ "$version_code" == 3106 || "$version_code" == 3107 || "$version_code" == 3108 || "$version_code" == 3112 || "$version_code" == 3117 || "$version_code" == 3118 || "$version_code" == 3120 || "$version_code" == 3121 || "$version_code" == 3122 || "$version_code" == 3123 || "$version_code" == 3124 || "$version_code" == 3125 || "$version_code" == 3147 || "$version_code" == 3148 || "$version_code" == 3216 ]]; then
    javac -encoding UTF-8 --release 8 -cp "$work/classes:$android_jar" -d "$work/host-tests" \
        "$repo/android/root-app/ci/RootNetworkRecoveryPlanTest.java"
    java -cp "$work/classes:$work/host-tests:$android_jar" org.wbdnext.rootclient.RootNetworkRecoveryPlanTest
fi
jar cf "$work/classes.jar" -C "$work/classes" .
"$bt/d8" --lib "$android_jar" --min-api 28 --output "$work/dex" "$work/classes.jar"
if [[ "$version_code" == 3106 || "$version_code" == 3107 || "$version_code" == 3108 || "$version_code" == 3112 || "$version_code" == 3117 || "$version_code" == 3118 || "$version_code" == 3120 || "$version_code" == 3121 || "$version_code" == 3122 || "$version_code" == 3123 || "$version_code" == 3124 || "$version_code" == 3125 || "$version_code" == 3147 || "$version_code" == 3148 || "$version_code" == 3216 ]]; then
    license="${WBD_ANDROID_ISAL_LICENSE:?Native Android build requires the linked ISA-L license}"
    test -s "$license"
    install -D -m 0644 "$license" "$work/assets/licenses/isa-l-LICENSE.txt"
fi
"$bt/aapt2" compile --dir "$repo/android/root-app/res" -o "$work/resources.zip"
"$bt/aapt2" link -I "$android_jar" --manifest "$manifest" --min-sdk-version 28 --target-sdk-version 35 \
    --version-code "$version_code" --version-name "$version_name" -A "$work/assets" -o "$work/base.apk" "$work/resources.zip"
(cd "$work/dex" && zip -q "$work/base.apk" classes*.dex)
if [[ "$app_trace" == 1 ]]; then (cd "$work" && zip -q "$work/base.apk" "lib/$abi/libwbd_apptrace.so"); fi
"$bt/zipalign" -f 4 "$work/base.apk" "$work/aligned.apk"
# Qualification key only; do not replace any product signer or existing device package.
keytool -genkeypair -keystore "$work/test-key.p12" -storetype PKCS12 -alias androiddebugkey \
    -storepass android -keypass android -keyalg RSA -keysize 2048 -validity 3650 \
    -dname 'CN=WBD Android Qualification,O=WBD Next,C=US' >/dev/null 2>&1
mkdir -p "$(dirname "$out")"
"$bt/apksigner" sign --ks "$work/test-key.p12" --ks-pass pass:android --key-pass pass:android \
    --out "$out" "$work/aligned.apk"
"$bt/apksigner" verify --verbose --print-certs "$out"
if [[ "$mode" == ipv6-cellular-l3-native ]]; then
    # Verify the signed artifact's actual UI capability, not a build flag.
    python3 - "$out" <<'PY'
import sys, zipfile
with zipfile.ZipFile(sys.argv[1]) as z:
    [prefix] = [f"assets/native-{a}/" for a in ("arm64", "amd64") if f"assets/native-{a}/manifest.json" in z.namelist()]
    assert z.read(prefix+"managed-dns-policy-v1") == b"ipv4-owned-dns-v1\n"
    assert z.getinfo(prefix+"wbd-cn-geosite.txt").file_size > 0
    assert z.getinfo(prefix+"cn-geosite-provenance.json").file_size > 0
PY
fi
"$bt/aapt2" dump badging "$out" | grep -F "name='$package'"
"$bt/aapt2" dump xmltree "$out" --file AndroidManifest.xml > "$work/manifest.tree"
for component in RootClientActivity RootClientService RootDeviceVpnService; do
    grep -F "=\"org.wbdnext.rootclient.$component\"" "$work/manifest.tree" >/dev/null
done
printf 'WBD_M0_ANDROID_ROOT_APK source=%s mode=%s package=%s sha256=%s native_source=%s\n' \
    "$source_sha" "$mode" "$package" "$(sha256sum "$out" | awk '{print $1}')" "$native_source"
