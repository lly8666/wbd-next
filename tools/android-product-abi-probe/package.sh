#!/usr/bin/env bash
set -euo pipefail
base="$(cd "$(dirname "$0")" && pwd)"
sdk="$ANDROID_HOME"
out="$1"; artifacts="$2"
mkdir -p "$out"; out="$(realpath "$out")"; artifacts="$(realpath "$artifacts")"
ndk="$sdk/ndk/27.2.12479018"
llvm="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"
bt="$sdk/build-tools/35.0.0"
tmp="$(mktemp -d)"
trap 'rm -rf -- "$tmp"' EXIT
mkdir -p "$tmp/payload/lib" "$tmp/classes" "$tmp/dex"
for abi in arm64-v8a x86_64; do
  case "$abi" in
    arm64-v8a) target=aarch64-linux-android; goarch=arm64; machine='AArch64';;
    x86_64) target=x86_64-linux-android; goarch=amd64; machine='Advanced Micro Devices X86-64';;
  esac
  d="$tmp/payload/lib/$abi"; mkdir -p "$d"
  a="$artifacts/native-$goarch"
  test "$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["source_sha"])' "$a/manifest.json")" = "$(git rev-parse HEAD)"
  cp "$a/"*.so "$d/"
  cp "$a/manifest.json" "$out/$abi-manifest.json"
  cc="$llvm/${target}26-clang"
  "$cc" -Wall -Wextra -Werror -shared -fPIC -O2 -I"$a" "$base/bridge.c" -L"$d" -lwbd_go -ldl -Wl,-z,max-page-size=16384 -Wl,-z,common-page-size=16384 -Wl,-soname,libwbd_product_probe.so -o "$d/libwbd_product_probe.so"
  for lib in "$d/"*.so; do
    "$llvm/llvm-readelf" -h "$lib" | grep -F "$machine"
    "$llvm/llvm-readelf" -lW "$lib"
    "$llvm/llvm-readelf" -dW "$lib"
  done > "$out/$abi-elf.txt"
  "$llvm/llvm-readelf" -dW "$d/libwbd_go.so" | grep -F 'Shared library: [libwbd_engine.so]'
  "$llvm/llvm-readelf" -dW "$d/libwbd_product_probe.so" | grep -F 'Shared library: [libwbd_go.so]'
  python3 - "$llvm/llvm-readelf" "$d" <<'PY'
import pathlib,subprocess,sys
for path in pathlib.Path(sys.argv[2]).glob("*.so"):
    lines=subprocess.check_output([sys.argv[1], "-lW", str(path)],text=True).splitlines()
    loads=[l.split() for l in lines if l.strip().startswith("LOAD")]
    assert loads,path
    for x in loads:
        off,va,align=int(x[1],0),int(x[2],0),int(x[-1],0)
        assert align>=16384 and ((va-off)%16384)==0,(str(path),x)
    print(f"ELF_16K_PASS {path.name} LOAD={len(loads)}")
PY
done | tee "$out/native-receipt.txt"
javac -encoding UTF-8 -source 8 -target 8 -classpath "$sdk/platforms/android-35/android.jar" -d "$tmp/classes" "$base/ProbeActivity.java"
jar cf "$tmp/classes.jar" -C "$tmp/classes" .
"$bt/d8" --min-api 26 --lib "$sdk/platforms/android-35/android.jar" --output "$tmp/dex" "$tmp/classes.jar"
cp "$tmp/dex/classes.dex" "$tmp/payload/"
"$bt/aapt2" link -o "$tmp/unsigned.apk" --manifest "$base/AndroidManifest.xml" -I "$sdk/platforms/android-35/android.jar"
(cd "$tmp/payload"; zip -q -0 -r "$tmp/unsigned.apk" classes.dex lib)
"$bt/zipalign" -P 16 -f 4 "$tmp/unsigned.apk" "$tmp/aligned.apk"
keytool -genkeypair -keystore "$tmp/key.p12" -storetype PKCS12 -storepass local-probe -keypass local-probe -alias probe -keyalg RSA -keysize 3072 -validity 3650 -dname 'CN=WBD Product ABI Probe'
"$bt/apksigner" sign --ks "$tmp/key.p12" --ks-pass pass:local-probe --key-pass pass:local-probe --out "$out/WBD-H3422B-product-abi-probe.apk" "$tmp/aligned.apk"
"$bt/apksigner" verify --verbose "$out/WBD-H3422B-product-abi-probe.apk" > "$out/signature.txt"
"$bt/zipalign" -c -P 16 4 "$out/WBD-H3422B-product-abi-probe.apk"
"$bt/aapt2" dump badging "$out/WBD-H3422B-product-abi-probe.apk" > "$out/badging.txt"
unzip -l "$out/WBD-H3422B-product-abi-probe.apk" > "$out/zip.txt"
git rev-parse HEAD > "$out/SOURCE"
(cd "$out"; sha256sum *.apk > SHA256SUMS)

