#!/usr/bin/env bash
# This staging-only source experiment never changes the checked-in product.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
origin="$(realpath "$1")"
stage="$(mktemp -d "${RUNNER_TEMP:-/tmp}/h3428b.XXXXXXXX")"
trap 'rm -rf -- "$stage"' EXIT
go_source=a7a82db31fe736ffedee330795a3234d358f1984
test "$(git -C "$origin" rev-parse HEAD)" = "$go_source"
# Use the exact original Android product Go assembly, only up to native build.
python3 - "$stage/assemble.sh" <<'PY'
from pathlib import Path
import sys
s=Path("tools/m0_android_root_native_build.sh").read_text()
start=s.index('legacy="$stage/original-go"')
end=s.index('# Android prepares the rooted share outside the unchanged transport entry.')
Path(sys.argv[1]).write_text(s[start:end])
PY
source "$stage/assemble.sh"
# These pinned existing test companions track the original-Go overlay MSS.
cp r0/go_overlay/internal/realityfront/{tls_test.go,wire_qualification_test.go} "$legacy/internal/realityfront/"
python3 tools/go-real-tls-gate/stage_hooks.py "$legacy"
cp tools/go-real-tls-gate/real_tls_gate_test.go "$legacy/internal/realityfront/"
mkdir -p reports
git rev-parse HEAD > reports/SOURCE
(cd "$legacy"; go test -count=10 -race -v ./internal/realityfront -run '^TestH3428BRealTLSGate') 2>&1 | tee reports/tests.log
