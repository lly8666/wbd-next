# H3371 RouterOS native capability and isolated application qualification — 2026-12-31 UTC

## Conclusion

The earlier blocker was the virtual test environment. Using the ordinary KVM group in a disposable Ubuntu 22.04 CI VM, CHR 7.24.7 booted and completed both provisioning reboots. Current stock H3371 server entered READY in the actual CHR container. The current host kernel has no AF_XDP socket support (errno 97), which explains the observed native owner startup failure on the default Linux path. An already-existing Linux compatibility backend was exercised only in the isolated test, with the same frozen release binary; real Normal Off, Normal Fixed1 and Game4 Fixed1 business and owned Stop all passed. No change to product source, wire format, authentication, kernel, or physical device. The legacy sidecar and transparent splice are not part of this current product.

## Exact source and run sequence

Current product `0af1e173324824fc828619a72651c3af095c7737`, H3371. Frozen exact x64 production artifact 18344002430 from [52999677582](https://github.com/lly8666/wbd-next/actions/runs/52999677582), manifest and SHA verified, no test-probe exports.

- [53004664053](https://github.com/lly8666/wbd-next/actions/runs/53004664053), job 164119215566: real CHR container boot, current server TUN/full-cone and H3366 allocator policy readback, dual Rust architecture selected. Cold association completed on the client, but each server native owner immediately rejected at rust_loop_start rc=1; no application bytes delivered. Artifact 18345149752.
- [53006185494](https://github.com/lly8666/wbd-next/actions/runs/53006185494), job 164124351337: cold capability probe reported AF_XDP socket unsupported, normal AF_PACKET/ordinary sockets/TUN available. Same exact server binary, existing compatibility backend selected only in isolated fixture. Real nine TCP connections, half-close, UDP and SHA receipts passed. Client remained in the same authenticated session receiving health for about 24 min until overall job cancellation; the old fixture signalled a wrapper instead of confirming native process termination. Artifact 18347929946. Not a complete lifecycle PASS.
- [53010889794](https://github.com/lly8666/wbd-next/actions/runs/53010889794): exact owned process termination in the fixture, no product code modifications. Three independent CHR VMs, all strict Actions SUCCESS.

| Scene | Job ID | Artifact ID | Result |
|---|---:|---:|---|
| Normal Off DNAT | 164140150301 | 18347659785 | actual application + owned Stop PASS |
| Normal Fixed1 DNAT | 164140149563 | 18348554416 | actual application + owned Stop PASS |
| Game4 Fixed1 DNAT | 164140150051 | 18349147747 | actual application + owned Stop PASS |

Independently streamed and SHA-verified all three artifact ZIPs; each contains exact production source manifest, real client and origin application JSON, result exit=0, owner-stop markers, shared TUN reader joined and owned masquerade cleanup. Each completed 262144 bytes upload and 720896 bytes download, 9 TCP connections including eight concurrent flows; both distinct expected SHA256s matched, half-close and UDP echo succeeded. All three actual server logs reported AF_XDP socket errno=97, TUN available, current dual Rust selected, H3366 policy applied. No strict acceptance claimed for other grades, modes, ARM hardware, IPv6 or physical router.

## Architecture and performance interpretation

The current native Rust TCP stack, FEC, memory lifecycle, and owner logic are the appropriate foundation. The historical Linux transparent splice was explicitly retired by H2755, as recorded in the current feature registry, so do not resurrect the old BBR reference sidecar. The CHR kernel still lacks kernel BBR, fq and AF_XDP socket support; TUN and standard supported network capabilities were demonstrated. Maintain platform-specific supported I/O while keeping the current common transport logic, and use a documented production interface rather than shipping fixture settings. No assumption that RouterOS ARM has the same capabilities as this x64 image.

The CHR Free license is limited to 1 Mbps output per interface. The finite workload proves correctness and lifetime, not maximum throughput or per-unit CPU. For a defensible performance comparison use a licensed/supported CHR or authorized physical hardware, measure actual outer bytes/packets and CPU of the router and service separately, then compare same offered load and latency/loss, full group and generated/committed repairs. Current evidence supports not changing the common algorithm or importing the legacy data path. No additional repeat jobs initiated.
