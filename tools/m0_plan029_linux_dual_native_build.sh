#!/usr/bin/env bash
# PLAN029: same exact-SOURCE genuine Linux x86_64/aarch64 Go TLS+Rust owner.
# Two independent native runner jobs; native ISA only, no QEMU or Windows logic.
# Keep the ORIGINAL credential Go tree immutable. Include ALL current Go
# overlay files by the SAME source-locked installer/copy rules as the Linux
# x86 production build; a second stale hand-written list is not a release.
# BUILD ONLY: real application delivery, Stop and physical remain NOT_RUN.
set -euo pipefail
export WBD_RUST_TOOLCHAIN="${WBD_RUST_TOOLCHAIN:-1.85.1}"
case "${WBD_LINUX_GLIBC_BUILD_BASELINE:-2.31}" in
  2.31) exec bash tools/m0_linux_glibc231_build.sh ;;
  2.31-inner) test "$(getconf GNU_LIBC_VERSION)" = "glibc 2.31" ;;
  host) ;; # Explicit host baseline for same-SOURCE A/B only.
  *) exit 2 ;;
esac
: "${GITHUB_SHA:?exact source required}"
: "${GITHUB_WORKSPACE:?Actions workspace required}"
: "${RUNNER_TEMP:?Actions temp required}"
case "$(uname -m)" in
  x86_64) GO_ARCH=amd64 ;;
  aarch64) GO_ARCH=arm64 ;;
  *) echo "PLAN029_NATIVE_ISA_REQUIRED" >&2; exit 2 ;;
esac
test "${WBD_PLAN029_LINUX_EXPECTED_ARCH:?}" = "$(uname -m)"
test "$(git rev-parse HEAD)" = "$GITHUB_SHA"
GO_SOURCE=a7a82db31fe736ffedee330795a3234d358f1984
ISA_SOURCE=c387163fcbca62701d646149564c550c78a4f985
if [ ! -d legacy/.git ]; then
  git clone --quiet https://github.com/lly8666/wobuzhidao.git legacy
fi
git -C legacy checkout -q "$GO_SOURCE"
test "$(git -C legacy rev-parse HEAD)" = "$GO_SOURCE"
python3 -m unittest tests.test_m0_install_public_faketcp tests.test_m0_plan028_default_assembly -v
python3 tools/m0_install_public_faketcp.py --check-only
mkdir -p legacy/internal/faketcp legacy/internal/v4productcli legacy/cmd/wbd-v4-client legacy/cmd/wbd-v4-server
# The shared installer applies every pinned original+result FakeTCP blob:
# including H1285 pre-detach protected native M4 overflow and two tests.
python3 tools/m0_install_public_faketcp.py legacy
cp r0/go_overlay/internal/faketcp/raw_detached_data_linux.go legacy/internal/faketcp/
cp r0/go_overlay/internal/faketcp/raw_detached_data_linux_test.go legacy/internal/faketcp/
# Identical to the main Linux x86 original-Go production build:
# exact original TLS blob guard, 2 test collision owners, all named overlays.
python3 tools/m0_install_public_realityfront_tests.py legacy
for f in r0/go_overlay/internal/realityfront/*.go; do
  name="$(basename "$f")"
  case "$name" in
    tls_test.go|wire_qualification_test.go)
      continue ;;
    tls.go)
      test "$(git -C legacy hash-object internal/realityfront/tls.go)" = 518a18104803baf75c703fd8b038f2126beb8d64
      cp "$f" legacy/internal/realityfront/tls.go
      continue ;;
    policy_v3.go)
      test "$(git -C legacy hash-object internal/realityfront/policy_v3.go)" = 465fc76796f0893de2aa6d0481338bae789a4d13
      cp "$f" legacy/internal/realityfront/policy_v3.go
      continue ;;
  esac
  dst="legacy/internal/realityfront/$name"
  test ! -e "$dst" || { echo "refusing foreign source collision: $dst" >&2; exit 1; }
  cp "$f" "$dst"
done
cp r0/go_overlay/internal/v4productcli/*.go legacy/internal/v4productcli/
# Integrated Android/desktop sources include Linux-build-tagged sharing and
# DNS helpers. Copy the same checked-in subpackages as the Android assembly.
for pkg in rootjournal dnsnative; do
  mkdir -p "legacy/internal/v4productcli/$pkg"
  cp -a "r0/go_overlay/internal/v4productcli/$pkg/." "legacy/internal/v4productcli/$pkg/"
done
# H2212: the original x86/ARM direct-copy product path predates H2208.
# Install the SAME three v4routekey Go blobs as the canonical plan020 manifest;
# a standalone ARM bundle must not omit an imported production Go package.
python3 - <<'PY'
import hashlib,json,pathlib
root=pathlib.Path.cwd()
ops=json.loads((root/"r0/go_overlay/assembly/manifest-plan020-m0.json").read_text())["operations"]
for path in ("internal/v4routekey/short.go", "internal/v4routekey/short_test.go",
             "internal/v4routekey/cache.go", "internal/reconnect/budget.go",
             "internal/reconnect/budget_test.go"):
    row=[o for o in ops if o.get("path")==path]
    assert len(row)==1 and row[0].get("kind")=="create",path
    assert row[0].get("overlay_path")=="r0/go_overlay/"+path,path
    data=(root/row[0]["overlay_path"]).read_bytes()
    actual=hashlib.sha1(b"blob "+str(len(data)).encode()+b"\0"+data).hexdigest()
    assert actual==row[0]["result_blob"],path
    dest=root/"legacy"/path
    dest.parent.mkdir(parents=True,exist_ok=True)
    assert not dest.is_symlink(),path
    if dest.exists(): assert dest.read_bytes()==data,path
    else: dest.write_bytes(data)
print("H2212_ORIGINAL_GO_ROUTEKEY_SAME_MANIFEST_3_FILES_PASS",flush=True)
print("H3359_ORIGINAL_GO_RECONNECT_SAME_MANIFEST_2_FILES_PASS",flush=True)
PY
# H3129: use the exact already-validated request and lease definitions in
# the canonical manifest, as the Android and current Linux peer builders do.
python3 - legacy <<'PYLEASE'
import json, sys
from pathlib import Path
legacy=Path(sys.argv[1]).resolve()
assembly=Path("r0/go_overlay/assembly").resolve()
manifest=json.loads((assembly/"manifest-plan020-m0.json").read_text())
sys.path.insert(0,str(assembly))
from assemble import plan
paths={"internal/realityfront/admission.go","internal/logicaltunnel/lease_registry.go"}
wanted=[x for x in manifest["operations"] if x["path"] in paths]
assert len(wanted)==len(paths) and {x["path"] for x in wanted}==paths
assert all(x["kind"]=="replace" for x in wanted)
spec={k:manifest[k] for k in ("schema_version","legacy_source","rust_source")}
writes,_=plan(legacy,Path.cwd(),dict(spec,operations=wanted))
for path,data in writes:
    path.write_bytes(data)
print("H3147_LINUX_EXISTING_LEASE_ASSEMBLY_TWO_SOURCE_LOCKED_FILES_PASS",flush=True)
PYLEASE
cp r0/go_overlay/cmd/wbd-v4-client/main.go legacy/cmd/wbd-v4-client/
cp r0/go_overlay/cmd/wbd-v4-server/main.go legacy/cmd/wbd-v4-server/
# Original native Go 64/65 transition boundary, malformed hard-denials and
# Game2 stale-cold cross-generation isolation are mandatory, not optional.
(cd legacy && go test -count=1 ./internal/faketcp -run 'TestPLAN028PreDetach|TestStageTransition|TestDetachedDataKernelFilterPreservesHandshakeAndControl|TestDetachedAndroidIPv4DedicatedReceiverCanRetireWithoutEthernetFilter')
if [ ! -d "$RUNNER_TEMP/wbd-isa-l/.git" ]; then
  git clone --quiet https://github.com/intel/isa-l.git "$RUNNER_TEMP/wbd-isa-l"
fi
git -C "$RUNNER_TEMP/wbd-isa-l" checkout -q "$ISA_SOURCE"
test "$(git -C "$RUNNER_TEMP/wbd-isa-l" rev-parse HEAD)" = "$ISA_SOURCE"
export WBD_ISAL_PREFIX="$RUNNER_TEMP/wbd-isal-plan029-$(uname -m)"
export WBD_ISAL_SOURCE_SHA="$ISA_SOURCE"
(cd "$RUNNER_TEMP/wbd-isa-l" && ./autogen.sh &&
  ./configure --prefix="$WBD_ISAL_PREFIX" --disable-shared --enable-static &&
  make -j2 && make install)
test -s "$WBD_ISAL_PREFIX/lib/libisal.a"
nm -g "$WBD_ISAL_PREFIX/lib/libisal.a" > "$WBD_ISAL_PREFIX/isal-symbols.txt"
grep -E ' [TW] ec_encode_data$' "$WBD_ISAL_PREFIX/isal-symbols.txt"
echo "PLAN029_NATIVE_ISAL_ARCHIVE_SYMBOL_PASS"
rustup toolchain install "$WBD_RUST_TOOLCHAIN" --profile minimal
rustc +"$WBD_RUST_TOOLCHAIN" -vV
features=m0_v4_probe,m0_v4_embedded_go,m0_fec2_owner_probe,fec2_product_record,native_fec_acceleration
cargo +"$WBD_RUST_TOOLCHAIN" build --release --locked -p wbd-engine --features "$features"
# H3182: independent exact byte oracle and native release-only microbenchmark.
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-platform --lib ipv4_tcp::tests
WBD_H3182_CHECKSUM=0 cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-platform --lib ipv4_tcp::tests
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-platform --lib ipv6_tcp::tests
WBD_H3182_CHECKSUM=0 cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-platform --lib ipv6_tcp::tests
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-platform --lib rx_ipv4_tcp::tests
WBD_H3182_CHECKSUM=0 cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-platform --lib rx_ipv4_tcp::tests
WBD_H3206_CHECKSUM_RX=0 cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-platform --lib rx_ipv4_tcp::tests
WBD_H3206_CHECKSUM_RX=1 cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-platform --lib ipv6_tcp::tests
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-platform --lib h3206_rx_wide_microbenchmark -- --ignored --nocapture
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-engine --features "$features" --lib h3206_inner_large_payload_checksum_corruption_and_independent_oracle
WBD_H3182_CHECKSUM=0 cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-engine --features "$features" --lib h3206_inner_large_payload_checksum_corruption_and_independent_oracle
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-engine --features "$features" --lib h3213_inner_default_preserves_explicit_scalar_override
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-engine --features "$features" --lib v4_mtu_budget_ffi
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-engine --features "$features" --lib h3205_
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-engine --features "$features" --lib h3212_normal_shared_bidirectional_default_game_explicit_only
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-engine --features "$features" --lib server_cpu::tests
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-engine --features "$features" --lib v4_ingress_fair::
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-platform --lib h3196_kick_audit_preserves_checks_syscalls_errno_and_hist_population
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-platform --lib h3197_m4_worker_tests
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-engine --features "$features" --lib h3197_root_m4_fence
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-engine --features "$features" --lib h3197_existing_service_seat
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-engine --features "$features" --lib h3198_actor_scope_allows_staged_proof_only_after_original_turn
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-engine --features "$features" --lib h3199_game_flush_audit_natural_group_and_actual_lane_prefix
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-platform --lib h3201_group_shape_and_irreversible_lane_reports
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-engine --features "$features" --lib h3203_kind_is_original_envelope_not_phase
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-engine --features "$features" --lib a4_game_seat_requires_prior_source_actual_copied_id
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-engine --features "$features" --lib h3147_game_all_profiles_graded_pressure_is_local_and_bounded
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-platform --lib h3190_explicit_wide_prefix_and_original_limit
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-platform --lib h3182_checksum_microbenchmark -- --ignored --nocapture
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-codec --lib h3185_one_block_exact_against_stream_and_full_wire
WBD_H3185_HP_CORE=1 cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-codec --lib h3185_one_block_exact_against_stream_and_full_wire
cargo +"$WBD_RUST_TOOLCHAIN" test --release --locked -p wbd-codec --lib h3185_hp_core_microbenchmark -- --ignored --nocapture
cargo +"$WBD_RUST_TOOLCHAIN" test --locked -p wbd-engine --features "$features" --lib v4_game_lane::tests
cargo +"$WBD_RUST_TOOLCHAIN" test --locked -p wbd-engine --features "$features" --lib ownership_transfer_refreshes_new_flow_budget_without_rebuilding_owner
cargo +"$WBD_RUST_TOOLCHAIN" test --locked -p wbd-engine --features "$features" --lib v4_fec2_live_rx::tests
# Shared Linux protocol/core and bounded source policy, no Windows GUI/Direct claim.
cargo +"$WBD_RUST_TOOLCHAIN" test --locked -p wbd-engine --features "$features" --lib v4_client_startup_padding::tests
# H3285: lab tests above may deliberately compile the test-only ABI.
# For a release build, rebuild the actual artifact without either probe
# feature BEFORE linking the genuine Go binaries. Keep test artifacts in
# cargo's isolated fingerprint directories; never package them as release.
case "${WBD_PRODUCT_RELEASE:-0}" in
  0) export WBD_PRODUCT_RELEASE=0;;
  1)
    export WBD_PRODUCT_RELEASE=1
    features=m0_v4_embedded_go,fec2_product_record,native_fec_acceleration
    WBD_M0_ACK_PROBE=8 WBD_M0_ACK_PROBE_PORT=5402 cargo +"$WBD_RUST_TOOLCHAIN" test --locked -p wbd-engine --features "$features" --lib h3285_ack_measurement_requires_probe_build_and_explicit_nonzero
    cargo +"$WBD_RUST_TOOLCHAIN" build --release --locked -p wbd-engine --features "$features"
    ;;
  *) echo 'WBD_PRODUCT_RELEASE must be 0 or 1' >&2; exit 2;;
esac
export WBD_PACKAGED_RUST_FEATURES="$features"
test -s target/release/libwbd_engine.so
mkdir -p linux-plan029-public-bundle
export CGO_ENABLED=1 GOOS=linux GOARCH="$GO_ARCH" GOTOOLCHAIN=local
export CGO_LDFLAGS="-L$GITHUB_WORKSPACE/target/release -lwbd_engine"
export LD_LIBRARY_PATH="$GITHUB_WORKSPACE/target/release:${LD_LIBRARY_PATH:-}"
# Run ORIGINAL real Go TLS/crypto tests for both encrypted config
# directions, bounded/truncated framing, v1 fail-closed and verified mode.
# Pure original-Go protected TLS tests intentionally exclude the native
# embedded-Go test tag: its unrelated raw-kernel probes require additional
# fixture helpers. The real tagged native product still compiles/tests below.
(cd legacy && go test -count=1 ./internal/realityfront -run '^Test(H2202|F2Control)')
# Compile the genuine tagged production package and the specific current
# Auto bridge test file. Historical tagged RAW probe tests still reference
# retired fixture helpers and are not the selected Auto contract.
(cd legacy/internal/realityfront &&
  tags=wbd_v4_embedded_go,wbd_v4_fec2_product &&
  sources="$(go list -tags "$tags" -f '{{range .GoFiles}}{{.}} {{end}}{{range .CgoFiles}}{{.}} {{end}}' .)" &&
  go test -count=1 -v -tags "$tags" $sources bridge_v4_fec2_auto_live_linux_test.go -run '^TestV4Fec(Auto|2OriginalPositive)')
(cd legacy && go test -count=1 -tags wbd_v4_embedded_go,wbd_v4_fec2_product ./internal/v4productcli)
(cd legacy && go build -trimpath -buildvcs=false -tags wbd_v4_embedded_go,wbd_v4_fec2_product -o "$GITHUB_WORKSPACE/linux-plan029-public-bundle/wbd-v4-client" ./cmd/wbd-v4-client)
(cd legacy && go build -trimpath -buildvcs=false -tags wbd_v4_embedded_go,wbd_v4_fec2_product -o "$GITHUB_WORKSPACE/linux-plan029-public-bundle/wbd-v4-server" ./cmd/wbd-v4-server)
cp target/release/libwbd_engine.so linux-plan029-public-bundle/libwbd_engine.so
# Dynamic exports are from the actual copied ELF, not inferred from a
# passed build flag. Ordinary native owner APIs remain available.
if [ "$WBD_PRODUCT_RELEASE" = 1 ]; then
  nm -D --defined-only linux-plan029-public-bundle/libwbd_engine.so > "$RUNNER_TEMP/h3285-native-release-exports.txt"
  if grep -E ' (wbd_m0_test_probe_|wbd_m0_embedded_go_fec2_probe_|wbd_m0_embedded_go_bind_fec2_probe_|wbd_m0_embedded_go_loop_debug_pause_jumbo)' "$RUNNER_TEMP/h3285-native-release-exports.txt"; then
    echo 'H3285_TEST_PROBE_EXPORT_IN_RELEASE' >&2; exit 1
  fi
  grep -E ' wbd_m0_embedded_go_loop_start$' "$RUNNER_TEMP/h3285-native-release-exports.txt"
  for app in wbd-v4-client wbd-v4-server; do
    readelf -d "linux-plan029-public-bundle/$app" | grep -F libwbd_engine.so
    LD_LIBRARY_PATH="$GITHUB_WORKSPACE/linux-plan029-public-bundle" ldd -r "linux-plan029-public-bundle/$app" > "$RUNNER_TEMP/h3285-$app-ldd.txt" 2>&1
    if grep -Ei 'undefined symbol|not found' "$RUNNER_TEMP/h3285-$app-ldd.txt"; then exit 1; fi
  done
  echo H3285_RELEASE_NO_TEST_PROBE_EXPORTS_AND_REAL_GO_LINK_PASS
fi

(cd linux-plan029-public-bundle && sha256sum wbd-v4-client wbd-v4-server libwbd_engine.so > SHA256SUMS)
if [[ "${WBD_LINUX_GLIBC_BUILD_BASELINE:-}" == 2.31-inner ]]; then
  python3 tools/m0_linux_glibc_abi.py linux-plan029-public-bundle 2.31
else
  python3 tools/m0_linux_glibc_abi.py linux-plan029-public-bundle
fi
export WBD_BUILD_GLIBC="$(getconf GNU_LIBC_VERSION)"
python3 - <<'PY'
import hashlib,json,os,pathlib,platform,subprocess
p=pathlib.Path("linux-plan029-public-bundle")
names=("wbd-v4-client","wbd-v4-server","libwbd_engine.so")
hashes={n:hashlib.sha256((p/n).read_bytes()).hexdigest() for n in names}
assert all((p/n).stat().st_size>100000 for n in names)
assert platform.machine() in ("aarch64","x86_64")
assert platform.machine()==os.environ["WBD_PLAN029_LINUX_EXPECTED_ARCH"]
d={"schema_version":1,"source_sha":os.environ["GITHUB_SHA"],
   "original_go_sha":"a7a82db31fe736ffedee330795a3234d358f1984",
   "isa_l_source":"c387163fcbca62701d646149564c550c78a4f985",
   "rust":os.environ["WBD_RUST_TOOLCHAIN"],"rustc_vV":subprocess.check_output(["rustc","+"+os.environ["WBD_RUST_TOOLCHAIN"],"-vV"],text=True),"go":"1.23.12",
   "build_glibc":os.environ["WBD_BUILD_GLIBC"],
   "elf_version_needs":json.loads((p/"glibc-abi.json").read_text()),
   "architecture":platform.machine(),"sha256":hashes,
   "rust_native_fec_acceleration":True,
   "rust_features":os.environ["WBD_PACKAGED_RUST_FEATURES"].split(","),
   "production_release":os.environ["WBD_PRODUCT_RELEASE"]=="1",
   "test_probe_exports":False if os.environ["WBD_PRODUCT_RELEASE"]=="1" else None,

   "original_go_faketcp":"13-source-locked-records",
   "original_go_native_client_and_server":"all-current-v4productcli-overlay-files",
   "native_server_cold_cohort":"exact protected epoch PLUS original adjacent 5tuple",
   "scope":"NATIVE_LINUX_DUAL_ISA_BINARY_BUILD_ONLY",
   "raw_tun_tls_app_stop":"NOT_RUN","android_vpn":"NOT_RUN","openwrt_device":"NOT_RUN"}
p.joinpath("manifest.json").write_text(json.dumps(d,indent=2)+"\n")
print("PLAN029_LINUX_GO_RUST_SOURCE_LOCKED_BUILD_ONLY_PASS arch="+platform.machine(),flush=True)
PY
