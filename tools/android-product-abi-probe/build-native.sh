#!/usr/bin/env bash
# Generate a dedicated read-only ABI build from the unchanged product assembly.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
derived="$(mktemp "$root/tools/.h3422b-native.XXXXXXXX")"
trap 'rm -f -- "$derived"' EXIT
python3 - "$derived" <<'PY'
from pathlib import Path
import sys
s = Path("tools/m0_android_root_native_build.sh").read_text()
def once(old, new):
    global s
    assert s.count(old) == 1, old
    s = s.replace(old, new)
once('cp r0/go_overlay/cmd/wbd-v4-client/main_android.go "$legacy/cmd/wbd-v4-client/main.go"', '''cp r0/go_overlay/cmd/wbd-v4-client/main_android.go "$legacy/cmd/wbd-v4-client/main.go"
cp tools/android-product-abi-probe/export.go "$legacy/cmd/wbd-v4-client/product_abi_probe.go"''')
once('-ldflags="-linkmode=external" -tags wbd_v4_embedded_go,wbd_v4_fec2_product', '-buildmode=c-shared -ldflags="-linkmode=external -extldflags=-Wl,-z,max-page-size=16384,-z,common-page-size=16384,-soname,libwbd_go.so" -tags wbd_v4_embedded_go,wbd_v4_fec2_product')
once('"$tool/llvm-readelf" --program-headers "$stage/wbd-v4-client" | grep -F /system/bin/linker64', '''"$tool/llvm-readelf" --file-header "$stage/wbd-v4-client" | grep -E 'Type:.*DYN'
if "$tool/llvm-readelf" --program-headers "$stage/wbd-v4-client" | grep -F INTERP; then exit 1; fi
"$tool/llvm-readelf" -dW "$stage/wbd-v4-client" | grep -F 'Shared library: [libwbd_engine.so]' ''')
# Replace only the exact path token and manifest names, not the source directory.
s=s.replace('"$stage/wbd-v4-client"', '"$stage/libwbd_go.so"')
s=s.replace('"$out/wbd-v4-client"', '"$out/libwbd_go.so"')
once('names = ("wbd-v4-client", "libwbd_engine.so")','names = ("libwbd_go.so", "libwbd_engine.so")')
once('install -m 0644 "$engine" "$out/libwbd_engine.so"', '''install -m 0644 "$engine" "$out/libwbd_engine.so"
install -m 0644 "$stage/libwbd_go.h" "$out/libwbd_go.h"''')
once('"production_release": True', '"production_release": False')
once('Bionic build; original scoped Android carrier. Device page size/runtime not inferred.', 'Experimental c-shared packaging of the original product assembly; no network startup; not a release.')
Path(sys.argv[1]).write_text(s)
PY
# The temporary script resides in tools/ so the original script's root
# discovery and tracked-worktree checks remain intact.
bash "$derived" "$@"
