#!/usr/bin/env bash
set -euo pipefail
sdk="$ANDROID_HOME"
out="$1"
base="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf -- "$tmp"' EXIT
mkdir "$tmp/classes" "$tmp/dex"
javac -encoding UTF-8 -source 8 -target 8 -classpath "$sdk/platforms/android-35/android.jar" -d "$tmp/classes" "$base/Probe.java" "$base/ProbeInstrumentation.java"
jar cf "$tmp/probe-classes.jar" -C "$tmp/classes" .
"$sdk/build-tools/35.0.0/d8" --min-api 28 --lib "$sdk/platforms/android-35/android.jar" --output "$tmp/dex" "$tmp/probe-classes.jar"
(cd "$tmp/dex"; zip -q "$out/wbd-rootless-probe.jar" classes.dex)
unzip -t "$out/wbd-rootless-probe.jar"
bt="$sdk/build-tools/35.0.0"
"$bt/aapt2" link -o "$tmp/unsigned.apk" --manifest "$base/AndroidManifest.xml" -I "$sdk/platforms/android-35/android.jar"
(cd "$tmp/dex"; zip -q "$tmp/unsigned.apk" classes.dex)
"$bt/zipalign" -f 4 "$tmp/unsigned.apk" "$tmp/aligned.apk"
keytool -genkeypair -keystore "$tmp/probe.jks" -storepass android -keypass android -alias probe -keyalg RSA -keysize 2048 -validity 365 -dname 'CN=WBD H3417 test only'
"$bt/apksigner" sign --ks "$tmp/probe.jks" --ks-pass pass:android --key-pass pass:android --out "$out/wbd-rootless-probe-control.apk" "$tmp/aligned.apk"
"$bt/apksigner" verify "$out/wbd-rootless-probe-control.apk"
cp "$base/README.md" "$out/"
(cd "$out"; sha256sum wbd-rootless-probe.jar wbd-rootless-probe-control.apk > SHA256SUMS)
