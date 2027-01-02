#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
origin="$(realpath "$1")"
stage="$(mktemp -d "${RUNNER_TEMP:-/tmp}/h3437.XXXXXXXX")"
trap 'rm -rf -- "$stage"' EXIT
go_source=a7a82db31fe736ffedee330795a3234d358f1984
test "$(git -C "$origin" rev-parse HEAD)" = "$go_source"
python3 - "$stage/assemble.sh" <<'PY'
from pathlib import Path
import sys
s=Path("tools/m0_android_root_native_build.sh").read_text()
start=s.index('legacy="$stage/original-go"')
end=s.index('# Android prepares the rooted share outside the unchanged transport entry.')
Path(sys.argv[1]).write_text(s[start:end])
PY
source "$stage/assemble.sh"
cp r0/go_overlay/internal/realityfront/{tls_test.go,wire_qualification_test.go} "$legacy/internal/realityfront/"
python3 tools/h3437-real-cold/stage_hooks.py "$legacy"
cp tools/h3437-real-cold/{carrier_cgo.go,real_tap_cold_test.go} "$legacy/internal/realityfront/"
cargo +1.85.1 build --locked --release -p wbd-platform
rustc +1.85.1 --edition=2021 --crate-type=staticlib -C opt-level=3 \
 -L "dependency=$root/target/release/deps" --extern "wbd_platform=$root/target/release/libwbd_platform.rlib" \
 tools/h3437-real-cold/carrier.rs -o "$stage/libh3437tap.a"
(cd "$legacy"; CGO_ENABLED=1 CGO_LDFLAGS="-L$stage -lh3437tap -ldl -lpthread -lm -lrt -lutil" go test -race -c ./internal/realityfront -o "$stage/actor")
mkdir -p reports
git rev-parse HEAD > reports/SOURCE
for gate in 0 1;do
 for weak in 0 1;do
  sudo unshare --net -- python3 tools/h3437-real-cold/fixture.py "$stage/actor" "$root/reports" "$gate" "$weak" 2>&1 | tee "reports/gate$gate-weak$weak.log"
  grep -F "H3437_REAL_TAP gate=$([[ $gate == 1 ]] && echo true || echo false)" "reports/gate$gate-weak$weak.log"
 done
done
