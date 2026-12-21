"""Shared exact-source Windows assembly for cheap compile and native full CI.

No driver installation or product execution. --check-only needs no legacy clone.
The full path uses the same assembler, pinned original Go and bridge file list
that m0-wl-public-normal-full.yml used before preflight/full separation.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
ORIGINAL = "a7a82db31fe736ffedee330795a3234d358f1984"
MANIFEST = "r0/go_overlay/assembly/manifest-plan020-m0.json"
# bridge_v4_windows_fixed_stream.go now lives in the one exact manifest.
# Keep the test bridge in this list; never install the same source twice.
EXTRA_BRIDGES = {
    "realityfront": (
        "admission_v4.go", "bridge_v4_windows_private_owner.go",
        "bridge_v4_game_cold_set.go", # shared protected Game cohort validation
        "bridge_v4_windows_game_group.go", "bridge_v4_windows_game_server_group.go",
        "bridge_v4_windows_game_group_test.go",
        "bridge_v4_windows_fec2_abi_status_test.go", "bridge_v4_windows_auto_cohort_test.go",
        "bridge_v4_windows_fec2_owner.go", "bridge_v4_windows_fixed_stream_test.go",
        "bridge_v4_windows_wintun_lease.go", "bridge_v4_windows_wintun_lease_test.go",
        "bridge_v4_windows_scoped_client.go",
        # Recent original-Go private owner guard must compile in Windows
        # preflight, but NEVER auto-run the DLL/hardware-required test.
        "bridge_v4_windows_private_owner_test.go",
        "bridge_v4_windows_m2_batch_preflight_test.go",
        "bridge_v4_windows_open_validated_test.go",
        "bridge_v4_windows_m2_effective_test.go",
    ),
    "windowsownerlease": (
        "created_wintun_windows.go", "scoped_original_tls_native_wintun_windows.go",
        # Test-only source: cross-joined real TLS/M4 Game2/FEC2 and Wintun
        # identity. Compile by default, execute only with signed OS and
        # exact native DLL proof. Do not install plan020_local_mss init()
        # which would silently change the test-only global MSS to 1420.
        "created_wintun_windows_test.go",
        "original_go_tls_join_windows_test.go",
        "original_go_tls_game_windows_test.go",
        "original_go_tls_fec2_windows_test.go",
    ),
    "windowsclient": (
        # H1369 source existed but was never compiled in default Windows Go.
        "native_two_wintun_isolation_windows_test.go",
    ),
}
EXTRA_CLI_TESTS = ("m0_plan028_dual_native_slot_windows_test.go",)


def need(ok, message):
    if not ok:
        raise ValueError(message)


def git(root, *args):
    return subprocess.check_output(["git", "-C", str(root), *args])


def blob(data):
    return hashlib.sha1(b"blob " + str(len(data)).encode() + b"\0" + data).hexdigest()


def check_spec(spec, read_source):
    need(spec["legacy_source"] == ORIGINAL, "original Go SOURCE changed")
    for op in spec["operations"]:
        if op.get("overlay_path"):
            need(blob(read_source(op["overlay_path"])) == op["result_blob"],
                 "assembly blob mismatch: " + op["overlay_path"])


def replace_original_once(data, needle, replacement, path):
    need(data.count(needle) == 1, "frozen Npcap RX buffer anchor changed: " + path)
    return data.replace(needle, replacement)


def install_pinned_npcap_kernel_capture_buffer(root, legacy, output, source):
    """Patch ONLY the source-frozen Actions checkout, never the original Go repo.

    Npcap pcap_open_live defaults to a 1MiB kernel ring; pcap_setbuff must
    run before the first Go reader or handoff, not while pending M3 is live.
    TX-only cloned handles retain 1MiB via overlay NativeCaptureConfig.
    """
    config = legacy / "internal/faketcp/npcap.go"
    win = legacy / "internal/faketcp/npcap_windows.go"
    for file in (config, win):
        relative = str(file.relative_to(legacy)).replace("\\", "/")
        original = git(legacy, "show", ORIGINAL + ":" + relative)
        worktree = file.read_bytes()
        # Checkout may apply Windows core.autocrlf. Convert only the exact
        # unmodified original baseline before provenance check.
        need(worktree.replace(b"\r\n", b"\n") == original,
             "original Npcap source changed: " + relative)
        if worktree != original:
            file.write_bytes(original)
    config_before = config.read_bytes()
    config_after = replace_original_once(config_before,
        b"\tPersona    PacketPersona\n\tGeneration uint64\n}",
        b"\tPersona    PacketPersona\n\tGeneration uint64\n\tCaptureBufferBytes int // zero=16MiB original RX; TX clone=1MiB\n}",
        "npcap.go")
    win_before = win.read_bytes()
    marker = b"\tif setMinToCopy, err := dll.FindProc(\"pcap_setmintocopy\"); err == nil {"
    injection = (
        b"\t// Before ANY native RX or TLS business packet: enlarge the NPF kernel\n"
        b"\t// capture ring; resetting it after the Go-to-Rust handoff loses M3.\n"
        b"\tcaptureBytes := cfg.CaptureBufferBytes\n"
        b"\tif captureBytes == 0 { captureBytes = 16 << 20 }\n"
        b"\tif captureBytes < 1<<20 || captureBytes > 16<<20 {\n"
        b"\t\treturn nil, fmt.Errorf(\"Npcap kernel capture buffer outside owned bounds: %d\", captureBytes)\n"
        b"\t}\n"
        b"\tsetBuf, err := dll.FindProc(\"pcap_setbuff\")\n"
        b"\tif err != nil { return nil, fmt.Errorf(\"Npcap pcap_setbuff unavailable: %w\", err) }\n"
        b"\tif rc, _, _ := setBuf.Call(handle, uintptr(captureBytes)); int32(rc) != 0 {\n"
        b"\t\treturn nil, fmt.Errorf(\"Npcap pcap_setbuff %d bytes failed: %s\", captureBytes, pcapError(getErr, handle))\n"
        b"\t}\n"
        b"\tfmt.Printf(\"WBD_WINDOWS_NPCAP_KERNEL_BUFFER_ACCEPTED bytes=%d\\n\", captureBytes)\n"
    )
    win_after = replace_original_once(win_before, marker, injection + marker, "npcap_windows.go")
    config.write_bytes(config_after)
    win.write_bytes(win_after)
    # Current M4-authorized Go overlay must stay byte-for-byte immutable.
    # Only the assembled Actions copy of the TX-only clone gets a 1MiB ring.
    # This change runs AFTER manifest validation and before any Go compilation.
    cloned = legacy / "internal/faketcp/npcap_native_handoff_windows.go"
    original_clone = cloned.read_bytes()
    donor = git(root, "show", source + ":" + "r0/go_overlay/internal/faketcp/npcap_native_handoff_windows.go")
    need(original_clone == donor, "assembled immutable NPF clone changed")
    # Avoid replacing a generic return from a different method in the donor.
    exact = b"func(e *NpcapEndpoint) NativeCaptureConfig()(NpcapConfig,error){"
    need(original_clone.count(exact)==1, "missing exact NPF native capture clone")
    old_return = b" return e.cfg,nil\n}\n"
    new_return = b" cfg:=e.cfg\n cfg.CaptureBufferBytes=1<<20\n return cfg,nil\n}\n"
    need(original_clone.count(old_return)==1, "ambiguous NPF clone final return")
    clone_after=original_clone.replace(old_return,new_return)
    cloned.write_bytes(clone_after)
    output.mkdir(parents=True, exist_ok=True)
    receipt = {"scope":"ACTION_CHECKOUT_ONLY_ORIGINAL_GO_PINNED",
       "original_source":ORIGINAL,
       "pcap_default_ring_bytes":1<<20,"rx_ring_requested_bytes":16<<20,
       "tx_bpf_rejected_clone_ring_bytes":1<<20,
       "api":"Npcap pcap_setbuff before pcap_setmode/BPF/first packet",
       "patched_file_sha256":{
         "internal/faketcp/npcap.go":hashlib.sha256(config_after).hexdigest(),
         "internal/faketcp/npcap_windows.go":hashlib.sha256(win_after).hexdigest(),
         "internal/faketcp/npcap_native_handoff_windows.go":hashlib.sha256(clone_after).hexdigest()}}
    (output/"windows-npcap-ring-source.json").write_text(json.dumps(receipt,indent=2)+"\n")
    return receipt

def prepare(root, legacy, output, source, spec):
    need(git(legacy, "rev-parse", "HEAD").decode().strip() == ORIGINAL, "legacy checkout SOURCE changed")
    # Normalize bytes from Git just as the original workflow did; Windows
    # checkout newline conversion must not change frozen assembly hashes.
    for op in spec["operations"]:
        if op["kind"] == "replace":
            data = git(legacy, "show", ORIGINAL + ":" + op["path"])
            need(blob(data) == op["original_blob"], "original blob mismatch: " + op["path"])
            target = legacy / op["path"]
            need(target.is_file(), "missing replacement target")
            target.write_bytes(data)
        if op.get("overlay_path"):
            (root / op["overlay_path"]).write_bytes(git(root, "show", source + ":" + op["overlay_path"]))
    output.mkdir(parents=True, exist_ok=True)
    subprocess.run([os.sys.executable, str(root / "r0/go_overlay/assembly/assemble.py"),
                    "--legacy-root", str(legacy), "--overlay-root", str(root),
                    "--manifest", str(root / MANIFEST), "--receipt", str(output / "assembly.json")], check=True)
    # WinXDP does not create a pcap capture buffer. Historical helper is not invoked.
    # H2210: the single manifest now installs the H2208 KDF into both
    # original-Go Windows and Linux checkouts. Verify rather than copying
    # a second, source-unlocked KDF or shadowing the assembled package.
    src = "r0/go_overlay/internal/v4routekey/"
    dest = legacy / "internal" / "v4routekey"
    for name in ("short.go", "short_test.go", "cache.go"):
        target = dest / name
        expected = git(root, "show", source + ":" + src + name)
        need(target.is_file() and not target.is_symlink() and
             target.read_bytes() == expected,
             "H2210 original Go route-key assembled source mismatch: " + name)
    cli = legacy / "cmd" / "wbd-client" / "main_windows.go"
    original = cli.read_text(encoding="utf-8")
    substitutions = [
      ('\t"github.com/lly8666/wobuzhidao/internal/realityfront"\n',
       '\t"github.com/lly8666/wobuzhidao/internal/realityfront"\n\t"github.com/lly8666/wobuzhidao/internal/v4routekey"\n'),
      ('\t\trouteKeyHex        = flag.String("route-key-hex", "", "32B pre-shared TLS entry route key in hex")',
       '\t\trouteKeyHex        = flag.String("route-key-hex", "", "32B pre-shared TLS entry route key in hex")\n'
       '\t\trouteKeyShort = flag.String("route-key", "", "8..32 ASCII letters/digits, offline v2 once with persistent 32-byte cache")'),
      ('\tif handleVersion() {\n',
       '\tif *routeKeyShort != "" {\n'
       '\t\tif *routeKeyHex != "" || *routeKeyHexFile != "" {\n'
       '\t\t\treturn errors.New("route-key and route-key-hex/-file are mutually exclusive")\n'
       '\t\t}\n'
       '\t\tcachePath, e := v4routekey.DefaultCachePath("client", *serverName)\n'
       '\t\tif e != nil {return e}\n'
       '\t\tderived, _, e := v4routekey.Resolve(*routeKeyShort, cachePath)\n'
       '\t\tif e != nil {return e}\n'
       '\t\t*routeKeyHex = hex.EncodeToString(derived)\n'
       '\t}\n'
       '\tif handleVersion() {\n'),
      ('if f.Name == "password" || f.Name == "route-key-hex" {',
       'if f.Name == "password" || f.Name == "route-key-hex" || f.Name == "route-key" {'),
    ]
    for before, after in substitutions:
        need(original.count(before) == 1, "H2207 Windows short-key original-Go source drift: " + before[:50])
        original = original.replace(before, after)
    # H2214: PLAN020 manifest already installs the original-Go TLS flag.
    # Do not declare it twice in the exact-source assembled Windows client.
    flag_anchor = '\t\tserverName         = flag.String("server-name", "", "recognized TLS server name")'
    verify_flag = '\t\ttlsVerifyServer = flag.Bool("tls-verify-server", false,'
    need(original.count(flag_anchor) == 1, "H2214 Windows TLS flag anchor drift")
    need(original.count(verify_flag) == 1,
         "H2214 original-Go assembled TLS verification flag missing or duplicated")
    cfg_anchor = 'ServerName: *serverName, RouteKey: routeKey, Timeout: 15 * time.Second,'
    need(original.count(cfg_anchor) == 1, "H2214 original Windows TLS config source drift")
    original = original.replace(cfg_anchor,
        'ServerName: *serverName, RouteKey: routeKey, VerifyServer: *tlsVerifyServer, Timeout: 15 * time.Second,')

    # Optional WBD-local upstream identity. No wire or global OS metric change.
    anchors = [
        ('\t\tcontrolStdin       = flag.Bool("control-stdin",', '\t\touterUplinkGUID = flag.String("uplink-guid", "", "optional Windows host adapter GUID; empty is automatic")\n\t\tcontrolStdin       = flag.Bool("control-stdin",'),
        ('\tif handleVersion() {\n', '\tif err := windowsclient.ValidateWindowsUplinkGUID(*outerUplinkGUID); err != nil { return err }\n\tif handleVersion() {\n'),
        ('ServerIP:serverIP,ServerHost:serverHost,ServerPort:', 'OuterUplinkGUID:*outerUplinkGUID,ServerIP:serverIP,ServerHost:serverHost,ServerPort:'),
    ]
    for before, after in anchors:
        need(original.count(before) == 1, "Windows selected uplink CLI anchor: " + before[:45])
        original = original.replace(before, after)
    cli.write_text(original, encoding="utf-8", newline="\n")
    route_path = legacy / "internal" / "windowsclient" / "underlay_windows.go"
    ra = git(legacy, "show", ORIGINAL + ":internal/windowsclient/underlay_windows.go").decode("utf-8")
    need(route_path.read_text(encoding="utf-8") == ra, "Windows IPv4 original underlay drift")
    start = "func DiscoverPhysicalUnderlay(server4 netip.Addr, excludedInterfaceIndex uint32) (PhysicalUnderlay, error) {"
    call = "routes, err := nativeIPv4Routes(adapters, server4, excludedInterfaceIndex)"
    need(ra.count(start) == ra.count(call) == 1, "Windows IPv4 route scope anchors")
    ra = ra.replace(start, start + """
	return DiscoverPhysicalUnderlayOnInterface(server4, excludedInterfaceIndex, 0)
}

// A nonzero uplink restricts existing Windows route candidates only.
func DiscoverPhysicalUnderlayOnInterface(server4 netip.Addr, excludedInterfaceIndex, uplink uint32) (PhysicalUnderlay, error) {""")
    ra = ra.replace(call, "routes, err := nativeIPv4Routes(scopeWindowsIPv4Adapters(adapters, uplink), server4, excludedInterfaceIndex)")
    route_path.write_text(ra, encoding="utf-8", newline="\n")
    receipt = {"source_sha": source, "key_source": src,
               "windows_cli": "derived_before_TLS_no_wire_modification",
               "cli_rejects_legacy_mixed": True, "secret_check_config_redacted": True}
    (output / "h2207-short-route-key-source.json").write_text(json.dumps(receipt, indent=2) + "\n")
    for part, names in EXTRA_BRIDGES.items():
        dest = legacy / "internal" / part
        dest.mkdir(parents=True, exist_ok=True)
        for name in names:
            relative = "r0/go_overlay/internal/" + part + "/" + name
            target = dest / name
            data = git(root, "show", source + ":" + relative)
            need(len(data) > 60, "empty bridge: " + relative)
            need(b"package realityfront" in data if name in ("admission_v4.go", "bridge_v4_game_cold_set.go")
                 else data.startswith(b"//go:build windows"), "wrong bridge target: " + relative)
            if name == "admission_v4.go" and target.exists():
                # The single exact PLAN020 manifest now assembles the same
                # original-Go V4 admission. Do not create a second owner:
                # only reuse a byte-identical, non-symlink SOURCE file.
                need(target.is_file() and not target.is_symlink()
                     and target.read_bytes() == data,
                     "existing Go admission source differs from pinned manifest")
                continue
            need(not target.exists(), "competing original/overlay owner: " + relative)
            target.write_bytes(data)
    # The original H1381 two native Windows account slots test is a
    # separate command package. Keep this explicit and source-pinned; never
    # install a second copy or alter the production GUI singleton.
    for name in EXTRA_CLI_TESTS:
        relative = "r0/go_overlay/cmd/wbd-client/" + name
        data = git(root, "show", source + ":" + relative)
        need(data.startswith(b"//go:build windows") and
             b"TestPLAN028H1381RealWindowsTwoOriginalNativeDeviceSlots" in data,
             "invalid original Windows two-account guard: " + name)
        target = legacy / "cmd" / "wbd-client" / name
        need(not target.exists() and not target.is_symlink(),
             "competing Windows native client guard: " + name)
        target.write_bytes(data)
    for path in ("internal/windowsownerlease/original_tls_native_product_windows.go",
                 "internal/windowsclient/native_real_product_service_windows.go",
                 "internal/windowsclient/native_udp_kernel_driver_windows.go"):
        need((legacy / path).is_file(), "product assembly missing: " + path)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check-only", action="store_true")
    parser.add_argument("--legacy-root", type=Path, default=ROOT / "legacy")
    parser.add_argument("--output", type=Path, default=ROOT / "result")
    args = parser.parse_args()
    source = git(ROOT, "rev-parse", "HEAD").decode().strip()
    need(source == os.environ.get("GITHUB_SHA", source), "checkout differs from event SOURCE")
    spec = json.loads(git(ROOT, "show", source + ":" + MANIFEST))
    check_spec(spec, lambda path: git(ROOT, "show", source + ":" + path))
    if not args.check_only:
        prepare(ROOT, args.legacy_root.resolve(), args.output.resolve(), source, spec)
    print(json.dumps({"source": source, "original_go": ORIGINAL,
                      "scope": "manifest_only" if args.check_only else "assembly_only",
                      "result": "PASS", "product_tests": "NOT_RUN"}))


if __name__ == "__main__":
    main()
