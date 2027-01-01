# H3371 RouterOS compatibility requalification — 2026-12-31 UTC

Scope: old dedicated ROS branch only; current product branch and runtime untouched. No physical router contacted or changed. Reuse the historical authorized isolated CHR lab and current production release, with no changes to authentication, packet format, network controls, routing behavior, or transport algorithms.

## Sources and historical qualification

- Historical fixture: `34820438a495af7fadba92dcc7e4401278c23850` on `experiment/m0-routeros-server`, originally branched at `fbce0649b5557d48199b5c0206424afd2677c232`.
- Current exact product: `0af1e173324824fc828619a72651c3af095c7737` (H3371), independently checked out and built with the existing production x86_64 glibc recipe, production release=true and test probe exports=false.
- 2026-11-26 historical CHR x86 7.24.7 functionality: [45777676652](https://github.com/lly8666/wbd-next/actions/runs/45777676652) routed/DNAT Normal; [45779286105](https://github.com/lly8666/wbd-next/actions/runs/45779286105) six ordinary DNAT modes passed, legacy TPROXY failed before client. Historical BBR sidecar was a reference, not current product or CPU qualification. These are not H3371 results.

## Current exact source build: PASS

[52999677582](https://github.com/lly8666/wbd-next/actions/runs/52999677582), build job 164102456934, artifact 18344002430, artifact ZIP SHA256 `f917f6210d34a7cde83fe23761f7a988b8dfc2820b2db74fbf3b90120ec50a2c`. Current server, client and engine manifest and checksums passed. This confirms a production x86 build, not runtime acceptance on ROS.

## CHR qualification: BLOCKED_ENVIRONMENT, no WBD application result

Two batches of four distinct functional scenes (routed, DNAT, Fixed1 DNAT, Game4 Fixed1 DNAT) used authentic finite TCP and UDP lab application fixtures, no external target.

| Run | Accelerator | CHR provisioning | WBD runtime/business |
|---|---|---|---|
| 52999677582 | automatic/KVM | 4/4 SPAWN_FAILED, permission denied opening KVM on reboot after container device-mode enable | NOT_RUN |
| 53001069022 | explicit software TCG, same frozen product bytes | 4/4 BOOT_TIMEOUT after 600 s; guest did not respond on management transport or serial | NOT_RUN |

Both failures occurred before container/WBD startup. No conclusion about current WBD compatibility, packet loss, routing, throughput, CPU or FEC quality follows. The original logs and artifact records remain accessible; both branch governance and maintenance checks passed.

The emulator is not a performance fixture. MikroTik's official [CHR licensing documentation](https://help.mikrotik.com/docs/spaces/ROS/pages/18350234/Cloud%20Hosted%20Router%20CHR) limits the Free license to 1 Mbps upload per interface. Thus even a successful functional boot would not establish line-rate performance. Do not bypass license or platform restrictions.

## Next performance qualification

Use a licensed/supported CHR instance or the user's authorized actual RouterOS hardware with container support. First confirm stock application readiness, supported device/backend and resources. Keep the current native server and standard supported network interface as the baseline; do not import the old optional reference sidecar or alter router kernel internals to force an unsupported capability. Test standard routed and NAT configurations at like-for-like authorized load, recording actual CPU (container and router separately), outer bytes/packets, application delivery, latency P99, loss, and repair completion. Compare single/multiple flows and both directions. The product should only receive a change when the current measured bottleneck justifies it. Native Linux outside the ROS container remains a valid performance reference, not proof of ROS equivalence.

Current status: exact build complete; functional and performance acceptance pending a functioning authorized runtime. No further repeat job initiated.
