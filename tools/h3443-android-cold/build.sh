#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
origin="$(realpath "$1")"; private="$(realpath -m "$2")"; mkdir -p "$private"; chmod 0700 "$private"
stage="$(mktemp -d "${RUNNER_TEMP:-/tmp}/h3443.XXXXXXXX")"
trap 'rm -rf -- "$stage"' EXIT
go_source=a7a82db31fe736ffedee330795a3234d358f1984
test "$(git -C "$origin" rev-parse HEAD)" = "$go_source"
python3 - "$stage/assemble.sh" <<'PY'
from pathlib import Path
import sys
s=Path("tools/m0_android_root_native_build.sh").read_text()
Path(sys.argv[1]).write_text(s[s.index('legacy="$stage/original-go"'):s.index('# Android prepares the rooted share outside the unchanged transport entry.')])
PY
source "$stage/assemble.sh"
cp r0/go_overlay/internal/realityfront/{tls_test.go,wire_qualification_test.go} "$legacy/internal/realityfront/"
python3 tools/h3437-real-cold/stage_hooks.py "$legacy"
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -days 2 \
 -keyout "$private/key.pem" -out "$private/cert.pem" -subj /CN=target.test -addext 'subjectAltName=DNS:target.test' >/dev/null 2>&1
python3 - "$private/cert.pem" "$legacy/internal/realityfront/h3443_fixture_config.go" <<'PY'
from pathlib import Path
import secrets,sys
cert=Path(sys.argv[1]).read_text()
Path(sys.argv[2]).write_text("package realityfront\nconst h3443CertPEM = `"+cert+"`\nconst h3443RouteKeyHex = \""+secrets.token_hex(32)+"\"\nconst h3443Password = \""+secrets.token_hex(16)+"\"\n")
PY
cp tools/h3443-android-cold/{proof.go,host_peer_test.go} "$legacy/internal/realityfront/"
(cd "$legacy"; go test -race -c ./internal/realityfront -o "$private/host-peer")
# Only after the independent original Linux peer binary is built, add the
# Android client fixture and C ABI. No product engine or CLI entry touched.
cp tools/h3437-real-cold/carrier_cgo.go "$legacy/internal/realityfront/"
cp tools/h3443-android-cold/client.go "$legacy/internal/realityfront/"
mkdir -p "$legacy/cmd/h3443-probe"
cp tools/h3443-android-cold/main.go "$legacy/cmd/h3443-probe/"
app="$root/tools/android-rootless-probe-app"
sdk="$ANDROID_HOME"; ndk="$sdk/ndk/27.2.12479018/toolchains/llvm/prebuilt/linux-x86_64/bin"
mkdir -p reports/build
for abi in arm64-v8a x86_64; do
 case "$abi" in arm64-v8a) target=aarch64-linux-android;goarch=arm64;; x86_64)target=x86_64-linux-android;goarch=amd64;; esac
 cc="$ndk/${target}26-clang"
 cargo +1.85.1 build --locked --release -p wbd-platform --target "$target"
 lib="$app/app/src/main/jniLibs/$abi";mkdir -p "$lib"
 rustc +1.85.1 --edition=2021 --crate-type=cdylib --target "$target" -C opt-level=3 -C linker="$cc" \
  -C link-arg=-Wl,-soname,libh3443carrier.so -C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-z,common-page-size=16384 \
  -L "dependency=$root/target/$target/release/deps" --extern "wbd_platform=$root/target/$target/release/libwbd_platform.rlib" \
  tools/h3437-real-cold/carrier.rs -o "$lib/libh3443carrier.so"
 (cd "$legacy"; GOOS=android GOARCH="$goarch" CGO_ENABLED=1 CC="$cc" CGO_LDFLAGS="-L$lib -lh3443carrier -Wl,-z,max-page-size=16384 -Wl,-z,common-page-size=16384" \
   go build -trimpath -buildvcs=false -buildmode=c-shared -ldflags="-linkmode=external -extldflags=-Wl,-z,max-page-size=16384,-z,common-page-size=16384,-soname,libh3443go.so" -o "$lib/libh3443go.so" ./cmd/h3443-probe)
 "$cc" -shared -fPIC -O2 -I"$lib" tools/h3443-android-cold/jni.c -L"$lib" -lh3443go -Wl,-z,max-page-size=16384 -Wl,-z,common-page-size=16384 -Wl,-soname,libh3443jni.so -o "$lib/libh3443jni.so"
 rm "$lib/libh3443go.h"
 "$ndk/llvm-readelf" -dW "$lib/libh3443go.so" | grep -F 'Shared library: [libh3443carrier.so]'
 "$ndk/llvm-readelf" -dW "$lib/libh3443jni.so" | grep -F 'Shared library: [libh3443go.so]'
 for so in "$lib/"*.so; do "$ndk/llvm-readelf" -h -lW -dW "$so";done > reports/build/"$abi-elf.txt"
 python3 - "$ndk/llvm-readelf" "$lib" <<'PY'
import pathlib,subprocess,sys
for p in pathlib.Path(sys.argv[2]).glob("*.so"):
    loads=[x.split() for x in subprocess.check_output([sys.argv[1],"-lW",str(p)],text=True).splitlines() if x.strip().startswith("LOAD")]
    assert loads and all(int(x[-1],0)>=16384 and (int(x[1],0)-int(x[2],0))%16384==0 for x in loads),p
    print("H3443_ELF_16K",p.name,len(loads))
PY
done | tee reports/build/native-receipt.txt
ver=8.10.2
curl -fL --retry 3 "https://services.gradle.org/distributions/gradle-$ver-bin.zip" -o "$private/gradle.zip"
curl -fL --retry 3 "https://services.gradle.org/distributions/gradle-$ver-bin.zip.sha256" -o "$private/gradle.sha"
echo "$(cat "$private/gradle.sha")  $private/gradle.zip" | sha256sum -c -
unzip -q "$private/gradle.zip" -d "$private"
(cd "$app"; "$private/gradle-$ver/bin/gradle" --no-daemon assembleRelease)
bt="$sdk/build-tools/35.0.0"
"$bt/zipalign" -P 16 -f 4 "$app/app/build/outputs/apk/release/app-release-unsigned.apk" "$private/aligned.apk"
keytool -genkeypair -keystore "$private/sign.p12" -storetype PKCS12 -storepass local-fixture -keypass local-fixture -alias fixture -keyalg RSA -keysize 3072 -validity 3650 -dname 'CN=WBD Private Fixture'
"$bt/apksigner" sign --ks "$private/sign.p12" --ks-pass pass:local-fixture --key-pass pass:local-fixture --out "$private/probe.apk" "$private/aligned.apk"
"$bt/zipalign" -c -P 16 4 "$private/probe.apk"
"$bt/apksigner" verify --verbose "$private/probe.apk" > reports/build/signature.txt
"$bt/aapt2" dump badging "$private/probe.apk" > reports/build/badging.txt
grep -F "versionCode='3443'" reports/build/badging.txt
! grep -F 'application-debuggable' reports/build/badging.txt
sha256sum "$private/probe.apk" | sed 's# /.*#  probe.apk#' > reports/build/APK_SHA256
git rev-parse HEAD > reports/SOURCE
