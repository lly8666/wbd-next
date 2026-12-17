"""H3042: validate successful stock CLI receipts without publishing input logs."""
import argparse
import json
from pathlib import Path
import re

PROFILES = {
    "normal4": "normal4",
    "ipv6-default-new": "normal6-default",
    "ipv6-qos-new": "normal6",
}
SHA1 = re.compile(r"[0-9a-f]{40}")
SHA256 = re.compile(r"[0-9a-f]{64}")

REQUIRED_STAGES = (
    "NATIVE_LEASE_BIND", "NATIVE_SHARED_TUN", "NATIVE_MTU", "NATIVE_RAW_RX",
    "NATIVE_KERNEL_TUN", "NATIVE_OPTIONS", "NATIVE_LOOP", "COLD_RTO_STOP",
    "DATA_HANDOFF", "UID_PRECHECK", "UID_APPLY",
)


class Rejected(Exception):
    """Fixed harness code only; never give raw input or os/subprocess errors."""


def check(ok, code):
    if not ok:
        raise Rejected(code)


def read_bounded(path, cap, code):
    try:
        with path.open("rb") as f:
            data = f.read(cap + 1)
    except OSError:
        raise Rejected(code) from None
    check(0 < len(data) <= cap, code)
    return data


def verify_business(path, source, profile):
    try:
        data = json.loads(read_bounded(path, 512 * 1024, "BUSINESS_RECEIPT_MISSING_OR_OVERSIZE"))
        check(data["source_sha"] == data["harness_sha"] == source, "BUSINESS_SOURCE_MISMATCH")
        check(data["expected_business_profiles"] == [profile], "BUSINESS_PROFILE_MISMATCH")
        check(data["status"] == "PASS_SCOPED" and
              data["business_qualification"] == "PASS_SCOPED_STOCK_ROOTED_CLI",
              "BUSINESS_NOT_PASSED")
        check(data["stock_selinux"] == "Enforcing" and data["adbd_uid_after"] == 2000 and
              data["stock_system"]["ro.build.version.sdk"] == "35" and
              data["stock_system"]["ro.product.cpu.abi"] == "x86_64" and
              data["ordinary_app_network"]["network_transport"] == "WIFI", "STOCK_SCOPE_UNVERIFIED")
        item = data["direct_cli_business"][profile]
        app, peer = item["tcp_udp"]["android"], item["tcp_udp"]["origin"]
        check(app["result"] == "PASS" and app["socket_path"] == "default-unbound" and
              app["app_foreground_requested"] == app["app_window_focused"] ==
              app["app_window_focused_after"] == "true" and
              app["udp_source"] == app["tcp_source"] == item["android_lease"],
              "ORDINARY_APP_PATH_UNVERIFIED")
        check(peer["tcp_bytes"] == [65573, 131101] and
              app["tcp_eof"] == peer["tcp_eof"] == "true" and
              app["udp_datagrams"] == peer["udp_datagrams"] == "4" and
              all(app[key] == peer[key] and SHA256.fullmatch(app[key])
                  for key in ("tcp_up", "tcp_down", "udp_up", "udp_down")),
              "BUSINESS_BYTES_UNVERIFIED")
        stop = item["stop"]
        check(stop["owned_tuns_removed"] is True and stop["android"]["joined_reader"] is True and
              stop["linux"]["joined_reader"] is True and
              "V4_PUBLIC_ANDROID_UID_ROUTE_REMOVED" in item["production_route_stop"],
              "OWNED_STOP_UNVERIFIED")
    except (KeyError, TypeError, ValueError):
        raise Rejected("BUSINESS_RECEIPT_INVALID") from None


GO_TIME = r"(?:[0-9]{4}/[0-9]{2}/[0-9]{2} [0-9]{2}:[0-9]{2}:[0-9]{2} )?"
PREFIX = "V4_PUBLIC_ANDROID_POSTAUTH_STAGE role=client "
ALL_PHASES = (*REQUIRED_STAGES, "REMOTE_PROOF", "GAME_COLD_LANE", "UID_READBACK")
CANDIDATE = re.compile(GO_TIME + r"V4_PUBLIC_PATH_CANDIDATE role=client generation=([1-9][0-9]{0,8})(?: |$)")
COLD_RX_RETIRED = re.compile(GO_TIME + r"V4_PUBLIC_ANDROID_IPV4_COLD_RX_RETIRED role=client")
READY = re.compile(GO_TIME + r"V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client(?: |$)")
STAGE_LINE = re.compile(
    GO_TIME + PREFIX + r"phase=(" + "|".join(ALL_PHASES) +
    r") outcome=(begin|ok|fail) elapsed_ms=(0|[1-9][0-9]{0,5})"
)
BARE_OR_TIMED_PREFIX = re.compile(GO_TIME + "V4_PUBLIC_ANDROID_POSTAUTH_STAGE(?: |$)")


def check_stages(raw, observed, require_retired_ipv4_rx=False):
    """Select the exact ready candidate, never stitch records across retries."""
    generation = None
    confirmed = None
    retired_ipv4_rx = 0
    for line in raw.decode("utf-8", errors="replace").split("\n"):
        # Output is from one process on Linux/Android; a CR anywhere in a
        # marker is not canonical, and arbitrary prefixes are not markers.
        candidate = CANDIDATE.match(line)
        if candidate:
            generation = int(candidate[1])
            observed.clear()
            retired_ipv4_rx = 0
            continue
        if BARE_OR_TIMED_PREFIX.match(line):
            match = STAGE_LINE.fullmatch(line)
            check(match is not None and len(line) <= 160, "POSTAUTH_MARKER_INVALID")
            phase, outcome, elapsed = match[1], match[2], int(match[3])
            check(elapsed <= 600000 and (outcome != "begin" or elapsed == 0),
                  "POSTAUTH_ELAPSED_INVALID")
            check(generation is not None and len(observed) < 32, "POSTAUTH_CANDIDATE_UNVERIFIED")
            observed.append({"phase": phase, "outcome": outcome, "elapsed_ms": elapsed})
        elif COLD_RX_RETIRED.fullmatch(line):
            if require_retired_ipv4_rx:
                check(generation is not None and observed and observed[-1]["phase"] == "DATA_HANDOFF" and
                      observed[-1]["outcome"] == "begin", "COLD_RX_RETIRE_OUTSIDE_HANDOFF")
            retired_ipv4_rx += 1
        elif READY.match(line):
            check(generation is not None and confirmed is None, "NATIVE_READY_NOT_UNIQUE")
            expected = list(REQUIRED_STAGES)
            if generation > 1:
                expected.insert(expected.index("UID_PRECHECK"), "REMOTE_PROOF")
            got = [(x["phase"], x["outcome"]) for x in observed]
            check(got == [(p, outcome) for p in expected for outcome in ("begin", "ok")],
                  "POSTAUTH_ORDER_OR_CLOSURE_UNVERIFIED")
            check(not require_retired_ipv4_rx or retired_ipv4_rx == 1, "COLD_RX_RETIRE_NOT_UNIQUE")
            confirmed = [sample for sample in observed if sample["outcome"] == "ok"]
    check(confirmed is not None, "NATIVE_READY_NOT_OBSERVED")
    return confirmed


def main():
    cli = argparse.ArgumentParser()
    cli.add_argument("--business-dir", type=Path, required=True)
    cli.add_argument("--group", choices=tuple(PROFILES), required=True)
    cli.add_argument("--source", required=True)
    cli.add_argument("--receipt", type=Path, required=True)
    cli.add_argument("--require-retired-ipv4-rx", action="store_true")
    opts = cli.parse_args()
    profile = PROFILES[opts.group]
    source = opts.source if SHA1.fullmatch(opts.source) else "UNVERIFIED"
    receipt = {"schema": "H3042_POSTAUTH_PROCESS_STAGE_V1", "source": source,
               "profile": profile, "status": "FAIL"}
    observed = []
    try:
        check(source != "UNVERIFIED", "SOURCE_ID_INVALID")
        # Validate original protected business separately. No diagnostic line
        # can substitute for the ordinary payload, authenticated UID or Stop.
        failure = None
        try:
            verify_business(opts.business_dir / "result.json", source, profile)
        except Rejected as error:
            failure = error
        try:
            raw = read_bounded(opts.business_dir / profile / "android-root-client.log",
                               1024 * 1024, "NATIVE_LOG_MISSING_OR_OVERSIZE")
            stages = check_stages(raw, observed, opts.require_retired_ipv4_rx)
        except Rejected:
            if failure is not None:
                raise failure from None
            raise
        if failure is not None:
            raise failure from None
        receipt.update(status="PASS", stages=stages)
        if opts.require_retired_ipv4_rx:
            receipt["retired_android_ipv4_cold_rx"] = True
    except Rejected as error:
        receipt["reason"] = str(error)
        receipt["stages"] = observed
    opts.receipt.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
    # Fixed typed values only, including failures. No print/log forwarding.
    print("H3042_POSTAUTH", profile, receipt["status"], receipt.get("reason", ""))
    return 0 if receipt["status"] == "PASS" else 1


if __name__ == "__main__":
    raise SystemExit(main())
