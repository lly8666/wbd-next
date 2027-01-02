#!/usr/bin/env bash
# H3456: original Android Bionic assembly, explicitly selected actual ordinary app c-shared host.
# Does not replace or edit the original Root build/default product.
# Build only: this command neither provisions Android nor starts any network.
set -euo pipefail
if [[ $# != 3 ]]; then
    echo "usage: $0 arm64|amd64 PINNED_ORIGINAL_GO_CHECKOUT ARTIFACT_DIR" >&2
    exit 2
fi
case "$1" in
    arm64) target=aarch64-linux-android; machine=AArch64 ;;
    amd64) target=x86_64-linux-android; machine="Advanced Micro Devices X86-64" ;;
    *) echo "unsupported Android host ABI: $1" >&2; exit 2 ;;
esac
arch=$1
origin=$(realpath "$2")
out=$(realpath -m "$3")
root=$(cd "$(dirname "$0")/../.." && pwd -P)
cd "$root"
source_sha=${WBD_ANDROID_SOURCE_SHA:-${GITHUB_SHA:-}}
[[ "$source_sha" =~ ^[0-9a-f]{40}$ && "$(git rev-parse HEAD)" = "$source_sha" ]]
test -z "$(git status --porcelain --untracked-files=no)"
go_source=a7a82db31fe736ffedee330795a3234d358f1984
test "$(git -C "$origin" rev-parse HEAD)" = "$go_source"
ndk=${WBD_ANDROID_NDK:-${ANDROID_NDK_HOME:-}}
test -n "$ndk"
grep -q '^Pkg.Revision = 27\.2\.12479018$' "$ndk/source.properties"
tool="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"
api=26
cc="$tool/${target}${api}-clang"
test -x "$cc"
g=${GO:-go}
cargo=${CARGO:-cargo}
rust=${RUSTC:-rustc}
export GOTOOLCHAIN=local
[[ "$("$g" version)" =~ ^go\ version\ go1\.23\.12\  ]]
[[ "$("$rust" --version)" =~ ^rustc\ 1\.85\.1\  ]]
profile=${WBD_ANDROID_NATIVE_PROFILE:-release}
case "$profile" in
    release) profile_args=(--release) ;;
    debug) profile_args=() ;;
    *) exit 2 ;;
esac
stage=$(mktemp -d "${RUNNER_TEMP:-/tmp}/wbd-android-native.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
legacy="$stage/original-go"
# Copy exact original files without importing any historical Android repository.
git clone -q --shared --no-checkout "$origin" "$legacy"
git -C "$legacy" checkout -q --detach "$go_source"
mkdir -p "$legacy/internal/faketcp" "$legacy/internal/v4productcli/rootjournal" "$legacy/cmd/wbd-v4-client"
python3 tools/m0_install_public_faketcp.py "$legacy"
cp r0/go_overlay/internal/faketcp/raw_detached_data_linux.go "$legacy/internal/faketcp/"
for f in r0/go_overlay/internal/realityfront/*.go; do
    name=${f##*/}
    case "$name" in
        *_test.go) continue ;;
        tls.go)
            test "$(git -C "$legacy" hash-object internal/realityfront/tls.go)" = 518a18104803baf75c703fd8b038f2126beb8d64 ;;
        policy_v3.go)
            test "$(git -C "$legacy" hash-object internal/realityfront/policy_v3.go)" = 465fc76796f0893de2aa6d0481338bae789a4d13 ;;
        *)
            test ! -e "$legacy/internal/realityfront/$name" ;;
    esac
    cp "$f" "$legacy/internal/realityfront/$name"
done
for subdir in internal/v4productcli internal/v4productcli/rootjournal internal/v4productcli/rstguard internal/v4productcli/dnsnative; do
    [[ -d "r0/go_overlay/$subdir" ]] || continue
    mkdir -p "$legacy/$subdir"
    for f in r0/go_overlay/"$subdir"/*.go; do
        name=${f##*/}
        case "$name" in *_test.go) continue ;; esac
        cp "$f" "$legacy/$subdir/$name"
    done
done
python3 - "$legacy" <<'PY'
import hashlib
import json
from pathlib import Path
import sys

legacy = Path(sys.argv[1]).resolve()
assembly = Path("r0/go_overlay/assembly").resolve()
manifest = json.loads((assembly / "manifest-plan020-m0.json").read_text())
# Use the same H3129 Go request and lease definitions as Linux and Windows.
# The checked manifest provides both the original and the resulting blob.
sys.path.insert(0, str(assembly))
from assemble import plan
paths = {"internal/realityfront/admission.go", "internal/logicaltunnel/lease_registry.go"}
wanted = [item for item in manifest["operations"] if item["path"] in paths]
assert len(wanted) == len(paths) and {item["path"] for item in wanted} == paths
assert all(item["kind"] == "replace" for item in wanted)
spec = {k: manifest[k] for k in ("schema_version", "legacy_source", "rust_source")}
writes, _ = plan(legacy, Path.cwd(), dict(spec, operations=wanted))
for path, data in writes:
    path.write_bytes(data)
for relative in ("internal/v4routekey/short.go", "internal/v4routekey/cache.go",
                 "internal/reconnect/budget.go"):
    [item] = [o for o in manifest["operations"] if o.get("path") == relative]
    assert item["kind"] == "create" and item["overlay_path"] == "r0/go_overlay/" + relative
    data = Path(item["overlay_path"]).read_bytes()
    assert hashlib.sha1(b"blob " + str(len(data)).encode() + b"\0" + data).hexdigest() == item["result_blob"]
    out = legacy / relative
    out.parent.mkdir(parents=True, exist_ok=True)
    assert not out.is_symlink()
    if out.exists():
        assert out.read_bytes() == data
    else:
        out.write_bytes(data)
PY
# Install only the frozen actual virtual carrier gate after the original overlay assembly.
python3 tools/m0_install_virtual_cold_gate.py "$legacy"
mkdir -p "$legacy/cmd/wbd-h3456-host"
cp tools/android16-rootless-client/native/main.go tools/android16-rootless-client/native/receipt.go tools/android16-rootless-client/native/jni.c "$legacy/cmd/wbd-h3456-host/"
# Same pinned ISA-L erasure codec as Linux, compiled for the actual Bionic
# ABI and API level. Linking a Linux/glibc archive (even when both say
# AArch64) is not supported. No compression or crypto units are needed.
isa_source=c387163fcbca62701d646149564c550c78a4f985
isa="$stage/isa-l"
git init -q "$isa"
git -C "$isa" fetch -q --no-tags --depth 1 https://github.com/intel/isa-l.git "$isa_source"
git -C "$isa" checkout -q --detach FETCH_HEAD
test "$(git -C "$isa" rev-parse HEAD)" = "$isa_source"
export WBD_ISAL_PREFIX="$stage/isal-prefix"
export WBD_ISAL_SOURCE_SHA="$isa_source" WBD_ISAL_ARTIFACT_TARGET="$target"
mkdir -p "$WBD_ISAL_PREFIX/lib"
case "$arch" in
    arm64)
        make -C "$isa" -f Makefile.unx -j2 units=erasure_code host_cpu=aarch64 arch=aarch64 \
            CC="$cc" AR="$tool/llvm-ar" CFLAGS_aarch64=-fPIC ASFLAGS_aarch64="-c -fPIC" lib
        ;;
    amd64)
        asm="$(command -v nasm)" # Android x86_64 erasure_code uses upstream NASM.
        make -C "$isa" -f Makefile.unx -j2 units=erasure_code host_cpu=x86_64 arch= \
            CC="$cc" AR="$tool/llvm-ar" AS="$asm" CFLAGS_=-fPIC lib
        ;;
esac
cp "$isa/bin/isa-l.a" "$WBD_ISAL_PREFIX/lib/libisal.a"
"$tool/llvm-nm" --defined-only "$WBD_ISAL_PREFIX/lib/libisal.a" > "$stage/isa-symbols.txt"
grep -E ' [TW] ec_encode_data$' "$stage/isa-symbols.txt"
grep -E ' [TW] ec_init_tables$' "$stage/isa-symbols.txt"
case "$arch" in
    arm64) grep -E ' [TW] ec_encode_data_neon$' "$stage/isa-symbols.txt" ;;
    amd64) grep -E ' [TW] ec_encode_data_avx2$' "$stage/isa-symbols.txt" ;;
esac
cp "$isa/LICENSE" "$stage/isa-l-LICENSE.txt"
export WBD_ANDROID_ISAL_SHA256="$(sha256sum "$WBD_ISAL_PREFIX/lib/libisal.a" | cut -d ' ' -f1)"
# Never build the legacy desktop probe into the Bionic product.
key=${target//-/_}
export RUSTC="$rust" CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$stage/target}"
# NDK r27 needs both flags for 16 KiB Android loaders. Use a dedicated
# Rust linker wrapper so the repository's Android target rustflags stay intact.
export WBD_ANDROID_NATIVE_CC="$cc"
page_flags=(-Wl,-z,max-page-size=16384 -Wl,-z,common-page-size=16384)
cat >"$stage/android-linker" <<'SH'
#!/usr/bin/env bash
exec "$WBD_ANDROID_NATIVE_CC" -Wl,-z,max-page-size=16384 -Wl,-z,common-page-size=16384 "$@"
SH
chmod 0755 "$stage/android-linker"
export "CARGO_TARGET_${key^^}_LINKER=$stage/android-linker"
export "CC_$key=$cc" "AR_$key=$tool/llvm-ar"
"$cargo" build --locked --target "$target" -p wbd-engine "${profile_args[@]}" \
    --features m0_v4_embedded_go,fec2_product_record,native_fec_acceleration,virtual_lan_m4_experiment
rust_dir="$CARGO_TARGET_DIR/$target/$profile"
engine="$rust_dir/libwbd_engine.so"
test -s "$engine"
# Host-independent archive/link proof. Actual backend dispatch is checked
# separately by a real FEC exchange on the Android test device.
"$tool/llvm-nm" --defined-only "$engine" > "$stage/isa-linked-symbols.txt"
grep -E ' [Tt] ec_encode_data$' "$stage/isa-linked-symbols.txt"
grep -E ' [Tt] ec_init_tables$' "$stage/isa-linked-symbols.txt"
export GOOS=android GOARCH="$arch" CGO_ENABLED=1 CC="$cc"
export CXX="$tool/${target}${api}-clang++"
export CGO_LDFLAGS="-L$rust_dir -lwbd_engine -llog ${page_flags[*]}"
(cd "$legacy"; "$g" build -trimpath -buildvcs=false \
    -buildmode=c-shared -ldflags="-linkmode=external" -tags wbd_v4_embedded_go,wbd_v4_fec2_product,wbd_virtual_lan_m4_experiment -o "$stage/libwbd_go.so" ./cmd/wbd-h3456-host)
"$tool/llvm-readelf" --file-header "$engine" | grep -F "$machine"
"$tool/llvm-readelf" --file-header "$stage/libwbd_go.so" | grep -F "$machine"
"$tool/llvm-readelf" --dynamic-table "$stage/libwbd_go.so" | grep -F libwbd_engine.so
"$tool/llvm-nm" -D --defined-only "$stage/libwbd_go.so" > "$stage/go-jni-symbols.txt"
for name in nativePrepare nativeSubmit nativeCancel nativeAbort; do
    grep -F "Java_org_wbdnext_android_rootless_GoNativeProductPort_$name" "$stage/go-jni-symbols.txt"
done
for name in register_fd_v1 establish_v1 poll_read_v1 read_v1 submit_ipv4_v1 wait_write_v1 quiesce_rx_v1 consume_entry_v1 start_entry_v1 late_ack_v1 revoke_late_v1 stop_v1; do
    "$tool/llvm-nm" -D --defined-only "$engine" | grep -F "wbd_m0_android_virtual_cold_$name" >/dev/null
done
test -z "$("$tool/llvm-readelf" --dynamic-table "$engine" "$stage/libwbd_go.so" | grep -E 'libc\.so\.6|ld-linux' || :)"
symbols="$("$tool/llvm-nm" -D --defined-only "$engine")"
if grep -E ' (wbd_m0_test_probe_|wbd_m0_embedded_go_fec2_probe_|wbd_m0_embedded_go_bind_fec2_probe_|wbd_m0_embedded_go_loop_debug_pause_jumbo)' <<<"$symbols"; then
    echo "H3285 test-only native export in Android product" >&2
    exit 1
fi
for name in commit abort attach_raw_rx_on_interface attach_tun loop_start stop; do
    grep -Eq "[[:space:]]wbd_m0_embedded_go_${name}$" <<<"$symbols"
done
# Assets are extracted before exec/dlopen. Check the two ELFs themselves,
# not archive-member alignment or the linker's command line.
WBD_ANDROID_ELF_LAYOUT=$(python3 - "$tool/llvm-readelf" "$stage/libwbd_go.so" "$engine" <<'PY'
import json
from pathlib import Path
import subprocess
import sys

page = 16384
layouts = {}
for filename in sys.argv[2:]:
    name = Path(filename).name
    loads, relros = [], []
    for line in subprocess.check_output([sys.argv[1], "-Wl", filename], text=True).splitlines():
        fields = line.split()
        if not fields or fields[0] not in ("LOAD", "GNU_RELRO"):
            continue
        kind, offset, va, _, _, memsz = fields[:6]
        off, start, size, align = [int(n, 0) for n in (offset, va, memsz, fields[-1])]
        if kind == "LOAD":
            if align < page or (off - start) % page:
                raise SystemExit(f"{name}: 16 KiB-incompatible LOAD: {line.strip()}")
            loads.append((start, start + size, align))
        else:
            relros.append((start, start + size))
    if not loads:
        raise SystemExit(f"{name}: no PT_LOAD found")
    relro_checks = []
    for start, end in relros:
        if end % page == 0:
            relro_checks.append("page_aligned_end")
        elif any(low <= start and high == end for low, high, _ in loads):
            relro_checks.append("fills_containing_load_tail")
        else:
            raise SystemExit(f"{name}: GNU_RELRO end 0x{end:x} shares a 16 KiB page with later data")
    layouts[name] = {"load_count": len(loads), "min_load_align": min(a for _, _, a in loads),
                     "relro": relro_checks}
print(json.dumps(layouts))
PY
)
export WBD_ANDROID_ELF_LAYOUT
# Publish only after architecture and expected original-owner ABI checks.
mkdir -p "$out"
cp "$stage/isa-l-LICENSE.txt" "$out/isa-l-LICENSE.txt"
install -m 0644 "$stage/libwbd_go.so" "$out/libwbd_go.so"
install -m 0644 "$engine" "$out/libwbd_engine.so"
export WBD_BUILD_OUT="$out" WBD_BUILD_SOURCE="$source_sha" WBD_BUILD_ORIGINAL="$go_source"
export WBD_BUILD_ARCH="$arch" WBD_BUILD_TARGET="$target" WBD_BUILD_API="$api" WBD_BUILD_PROFILE="$profile"
python3 - <<'PY'
import hashlib
import json
import os
from pathlib import Path

out = Path(os.environ["WBD_BUILD_OUT"])
names = ("libwbd_go.so", "libwbd_engine.so")
hashes = {name: hashlib.sha256((out/name).read_bytes()).hexdigest() for name in names}
manifest = {
    "architecture": {"arm64":"aarch64","amd64":"x86_64"}[os.environ["WBD_BUILD_ARCH"]],
    "go_arch": os.environ["WBD_BUILD_ARCH"],
    "source_sha": os.environ["WBD_BUILD_SOURCE"],
    "legacy_source_sha": os.environ["WBD_BUILD_ORIGINAL"],
    "target": os.environ["WBD_BUILD_TARGET"],
    "android_api": int(os.environ["WBD_BUILD_API"]),
    "profile": os.environ["WBD_BUILD_PROFILE"],
    "ndk": "27.2.12479018",
    "go": "1.23.12",
    "rust": "1.85.1",
    "rust_features": ["m0_v4_embedded_go", "fec2_product_record", "native_fec_acceleration","virtual_lan_m4_experiment"],
    "production_release": True,
    "test_probe_exports": False,
    "isa_l": {"source": os.environ["WBD_ISAL_SOURCE_SHA"], "target": os.environ["WBD_ISAL_ARTIFACT_TARGET"],
              "archive_sha256": os.environ["WBD_ANDROID_ISAL_SHA256"], "unit": "erasure_code", "native_preferred": True},
    "sha256": hashes,
    "elf_16k_layout": json.loads(os.environ["WBD_ANDROID_ELF_LAYOUT"]),
    "scope": "H3456 configurable ordinary experiment c-shared + same engine; runtime NOT_RUN",
    "native_exports_verified": True, "go_engine_dependency_verified": True
}
(out/"manifest.json").write_text(json.dumps(manifest, indent=2)+"\n")
(out/"SHA256SUMS").write_text("".join(f"{digest}  {name}\n" for name,digest in hashes.items()))
print(json.dumps(manifest))
PY
