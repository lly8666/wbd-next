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
javac -encoding UTF-8 -source 8 -target 8 -classpath "$sdk/platforms/android-35/android.jar" -d "$tmp/classes" "$base/Probe.java"
jar cf "$tmp/probe-classes.jar" -C "$tmp/classes" .
"$sdk/build-tools/35.0.0/d8" --min-api 28 --lib "$sdk/platforms/android-35/android.jar" --output "$tmp/dex" "$tmp/probe-classes.jar"
(cd "$tmp/dex"; zip -q "$out/wbd-rootless-probe.jar" classes.dex)
unzip -t "$out/wbd-rootless-probe.jar"
cp "$base/README.md" "$out/"
(cd "$out"; sha256sum wbd-rootless-probe.jar > SHA256SUMS)
