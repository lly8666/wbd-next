# H3310B — select explicit Windows L3 WinDivert compatibility, shared Game RX/TX

User requested high-performance alternative for AX200 Wi-Fi and USB adapters rather than requiring Hyper-V virtual switch. Official XDP Wi-Fi issue https://github.com/microsoft/xdp-for-windows/issues/178 remains open; H3309 existing single RSS queue repair is a different problem. Stock WinDivert is an L3 Windows WFP alternative, not a new tunnel protocol and not a replacement for WinXDP high-performance default.

**Selected exact runtime/package source `367c3d2dced685db0ff49c5c634b80ba9884dba0`**, user-visible compatibility only (GUI 网络出口 / 传输后端 / WinDivert（兼容）). WinXDP default, no silent fallback, no system switch setup, no server or Android change. Select Windows automatic physical routing; if explicitly selected interface disagrees with real best route, stop with actual route error (WinDivert outbound IfIdx ignored). IPv4/IPv6 cold DNS/authenticated route/owned WAL and real MTU checks preserved. No in-place MBB for WinDivert; full-generation renewal. Real AX200 and physical USB NOT_RUN. No security feature disabling; original signed stock SYS and pinned official unsigned user DLL. Optional WinDivert packaging indicated by `-IncludeWinDivert`, DLL only loaded on explicit selection.

## H3310 actual scope

[H3310 actual result](./H3310-WINDIVERT-BACKEND-ACTUAL-RESULT.md) archives exact 6209 product 7-mode actual scope, six paired 60s comparisons + four short scopes. All formal business integrity/owned Stop correct, Windows WinDivert TX uncertainty zero. Normal one-port path in H3310B has byte-identical filter and no changed Normal staging/scheduler/protocol; shared exact port-set unit includes v4/v6 one, two, four. H3310B actual additional Game scopes below. Initial H3310 complete pairs and missing counterpart recovery evidence distinguished, no false overall Action-success claims for post-business old harness assertions.

## H3310B exact paired benefit and tradeoff

[Hosted actual qualification](https://github.com/lly8666/wbd-next/actions/runs/52261532813) all 3 jobs SUCCESS. Same host, identical Linux peer 485a7ee3, both forced real WinDivert; exact old6209 and new367c packages, one 60s pair in each direction (DOWN AB, UP BA), plus 35s Game2 Fixed new actual, all 5 formal arms exact two TCP SHA/EOF, real owned Stop, verified actual one RX handle with correct full port set and native TX complete receipts, uncertainty=0. No further repeated tests.

| Game4 Fixed6 IPv6 GE20 | old per-lane | B shared/mixed | Result |
|---|---:|---:|---|
| DOWN TCP Mbps |32.00|31.64|−1.13% |
| DOWN Win CPU seconds/GiB |246.05|236.23|−3.99% |
| DOWN RX batches / avg |420979 / 3.21|260810 / 5.25|calls −38.0%, avg +63.5% |
| DOWN TX calls / avg |447296 / 2.57|331390 / 3.73|calls −25.9%, avg +45.6% |
| DOWN UDP small/bulk missing |0/0|0/0|unchanged |
| DOWN voice100 P99 ms |439.64|434.78|slight improvement |
| UP TCP Mbps |52.33|39.22|−25.07%, new host multiple cores ≥95%, old no ≥95 intervals |
| UP Win CPU seconds/GiB |174.72|224.49|+28.48%; absolute Win process CPU64.78→62.98s |
| UP RX batches / avg |249851 / 2.26|157461 / 3.84|calls −37.0%, avg +69.5% |
| UP TX calls / avg |231094 / 5.06|195206 / 6.64|calls −15.5%, avg +31.1%, despite more copied packets |
| UP UDP small/bulk missing (~6000 sent each) |1422/1611|319/408|−77.6% / −74.7% missing |
| UP voice100 P99 ms |887.58|692.75|−21.95% |

DOWN direct P99 9.64→8.07ms, zero loss, no persistent core pressure, internal0.0716→0.0406%, Linux unit CPU+3.84%. UP direct10.74→17.15ms zero loss, new runner saturated 5 intervals whole host and 4/4/3 intervals core0/1/2 ≥95, previous no such intervals; Linux unit211.54→292.05. No claim that optimization universally increases throughput or lowers per-unit CPU; clear actual syscall/batch improvements and uplink business quality at a throughput/CPU tradeoff in congested sample. Choose B for simpler compatibility architecture and much better sparse business quality despite the uplink throughput caveat, not a high-speed substitute for WinXDP. Game2 Fixed new real35s DOWN97.72Mbps with one shared RX handle, RX/TX avg6.84/3.98, Win unit61.60, UDP3/10; prior different runner 43.93M is not a causal improvement claim. Artifacts [Game4 DOWN18037740253](https://github.com/lly8666/wbd-next/actions/runs/52261532813/artifacts/18037740253), [UP18037695305](https://github.com/lly8666/wbd-next/actions/runs/52261532813/artifacts/18037695305), [Game2 Fixed18035258374](https://github.com/lly8666/wbd-next/actions/runs/52261532813/artifacts/18035258374).

## Selected package

[Exact no-probe native build 52260297225](https://github.com/lly8666/wbd-next/actions/runs/52260297225) SUCCESS, 32 targeted native tests, 3 new Go contracts, real ABI99/99, GUI477/477, 24 manifest file hashes, all AMD64, stock WinXDP/Wintun and WinDivert official pinned dependencies/license. [Artifact18036201073](https://github.com/lly8666/wbd-next/actions/runs/52260297225/artifacts/18036201073) outer SHA c1c10f52951285d899e31ee34dbc2e58fb2d2bcd6f0bbbe256601fcd64b19e1c. Inner portable ZIP 13,928,063B SHA256 **359cc6b296dcd353bac81e369cea01d67b1c7db8e342ffcf1f4cd01d3042444e**. H3310 initial package 6209 rollback source/pin in prior actual document. No user device modifications, no physical Wi-Fi claim, all actions stopped. Physical AX200 compatibility remains practical next step; automatic selection must not be claimed default before that.

```feature-impact
{"kind":"updated","ids":["windows-native-transport"],"reason":"Select scoped explicit WinDivert L3 compatibility with actual native binary and seven-mode qualification, shared Game portset/ready batches and measured quality/performance tradeoffs; WinXDP remains default and physical AX200 qualification outstanding."}
```
