#!/usr/bin/env bash
set -euo pipefail
base="$(cd "$(dirname "$0")" && pwd)"
sdk="$ANDROID_HOME"; out="$1"; mkdir -p "$out"; out="$(cd "$out" && pwd)"
ndk="$sdk/ndk/27.2.12479018"; llvm="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"; bt="$sdk/build-tools/35.0.0"
tmp="$(mktemp -d)"; trap 'rm -rf -- "$tmp"' EXIT
mkdir -p "$tmp/payload/lib" "$tmp/classes" "$tmp/dex" "$tmp/go"
root="$(cd "$base/../.." && pwd)"
cp "$base/go/"* "$tmp/go/"
for f in android_inner_tun_provider_android.go android_inner_tun_jni_android.go system_tun_fd_linux.go; do
 sed "s/^package v4productcli$/package main/" "$root/r0/go_overlay/internal/v4productcli/$f" > "$tmp/go/$f"
done
go version | grep go1.23.12
rustc +1.85.1 --version | grep 'rustc 1.85.1'
for abi in arm64-v8a x86_64; do
 case "$abi" in arm64-v8a) target=aarch64-linux-android; goarch=arm64; machine=AArch64;; x86_64) target=x86_64-linux-android; goarch=amd64; machine='Advanced Micro Devices X86-64';; esac
 d="$tmp/payload/lib/$abi"; mkdir -p "$d"; cc="$llvm/$target"26-clang
 CARGO_TARGET_DIR="$tmp/cargo" RUSTFLAGS="-C linker=$cc -C link-arg=-Wl,-soname,libh3436_vpn_fixture.so -C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-z,common-page-size=16384" cargo +1.85.1 build --offline --release --manifest-path "$base/rust/Cargo.toml" --target "$target"
 cp "$tmp/cargo/$target/release/libh3436_vpn_fixture.so" "$d/"
 (cd "$tmp/go"; GO111MODULE=off GOOS=android GOARCH="$goarch" CGO_ENABLED=1 CC="$cc" CGO_LDFLAGS="-L$d -lh3436_vpn_fixture -llog -Wl,-z,max-page-size=16384 -Wl,-z,common-page-size=16384" go build -tags wbd_v4_embedded_go -trimpath -buildvcs=false -buildmode=c-shared -ldflags="-linkmode=external -extldflags=-Wl,-z,max-page-size=16384,-z,common-page-size=16384,-soname,libh3436_go.so" -o "$d/libh3436_go.so" .)
 rm "$d/libh3436_go.h"
 for lib in "$d/"*.so; do
 "$llvm/llvm-readelf" -h "$lib" | grep -F "$machine"
 "$llvm/llvm-readelf" -lW "$lib"
 "$llvm/llvm-readelf" -dW "$lib"
 done > "$out/$abi-elf.txt"
 "$llvm/llvm-readelf" -dW "$d/libh3436_go.so" | grep -F 'Shared library: [libh3436_vpn_fixture.so]'
 "$llvm/llvm-readelf" --dyn-syms -W "$d/libh3436_go.so" | grep -F Java_org_wbdnext_vpncallbackprobe_ProbeVpnService_nativeStart
 python3 - "$llvm/llvm-readelf" "$d" <<'PY'
import pathlib,subprocess,sys
for path in pathlib.Path(sys.argv[2]).glob("*.so"):
    loads=[l.split() for l in subprocess.check_output([sys.argv[1], "-lW", str(path)],text=True).splitlines() if l.strip().startswith("LOAD")]
    assert loads
    for x in loads:
        off,va,align=int(x[1],0),int(x[2],0),int(x[-1],0)
        assert align>=16384 and (va-off)%16384==0,(str(path),x)
    print("ELF_16K_PASS",path.name)
PY
done | tee "$out/native-receipt.txt"
javac -encoding UTF-8 -source 8 -target 8 -classpath "$sdk/platforms/android-35/android.jar" -d "$tmp/classes" "$base/java/"*.java "$root/android/app/src/main/java/org/wbdnext/android/AndroidInnerTunOwner.java"
jar cf "$tmp/classes.jar" -C "$tmp/classes" .
"$bt/d8" --min-api 26 --lib "$sdk/platforms/android-35/android.jar" --output "$tmp/dex" "$tmp/classes.jar"
cp "$tmp/dex/classes.dex" "$tmp/payload/"
"$bt/aapt2" link -o "$tmp/unsigned.apk" --manifest "$base/AndroidManifest.xml" -I "$sdk/platforms/android-35/android.jar"
(cd "$tmp/payload"; zip -q -0 -r "$tmp/unsigned.apk" classes.dex lib)
"$bt/zipalign" -P 16 -f 4 "$tmp/unsigned.apk" "$tmp/aligned.apk"
keytool -genkeypair -keystore "$tmp/key.p12" -storetype PKCS12 -storepass local-probe -keypass local-probe -alias probe -keyalg RSA -keysize 3072 -validity 3650 -dname 'CN=WBD Callback Fixture'
"$bt/apksigner" sign --ks "$tmp/key.p12" --ks-pass pass:local-probe --key-pass pass:local-probe --out "$out/WBD-H3436-vpn-callback-probe.apk" "$tmp/aligned.apk"
"$bt/apksigner" verify --verbose "$out/WBD-H3436-vpn-callback-probe.apk" > "$out/signature.txt"
"$bt/zipalign" -c -P 16 4 "$out/WBD-H3436-vpn-callback-probe.apk"
"$bt/aapt2" dump badging "$out/WBD-H3436-vpn-callback-probe.apk" > "$out/badging.txt"
git rev-parse HEAD > "$out/SOURCE"
(cd "$out"; sha256sum *.apk > SHA256SUMS)
