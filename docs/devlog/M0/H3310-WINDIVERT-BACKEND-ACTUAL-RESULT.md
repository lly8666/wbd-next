# H3310 — actual Windows WinDivert compatibility results (packed L3 + GUI)

Exact product `6209fd0613ede3366989737233e1008058401061`, unchanged supported Linux ARM/x64 server protocol; actual Hosted WSL peer native artifact source `485a7ee3f6d3c3f3b6e5fb13a97a1f7b134f486b`. Explicit GUI WinDivert compatibility selector only; default WinXDP unchanged. WinDivert raw IP native Go cold/Rust dual worker, verified physical source/route, IPv4 /32 and L3-only IPv6 /128 escape, exact owned Stop; all existing modes reuse the same TLS/AEAD/Rust TCP/FEC/Game/QoS protocol. Direct packed ready TX does not create a second user-space copy or queue. Stock WinDivert kernel itself still copies/allocates and injects into the Windows IP stack. Native in-place MBB is not enabled for compatibility mode, which uses existing full generation renewal. No old-compatibility or physical AX200 test claim.

## Build/package

[Driver probe](https://github.com/lly8666/wbd-next/actions/runs/52254003821/artifacts/18033620677): official WinDivert2.2.2 API open, actual local UDP capture/reinject/exact delivery and close. Post-probe PowerShell summary failed only after real proof. Windows stock kernel SYS Authenticode Valid and DLL official unmodified unsigned with pinned SHA. No protection settings modified. Official corresponding source/license distributed. [Final native build](https://github.com/lly8666/wbd-next/actions/runs/52256825884) SUCCESS, 31 targeted Rust, 3 new Go contract tests, ABI99/99, GUI477/477 including nine selector checks, no probes. [Artifact](https://github.com/lly8666/wbd-next/actions/runs/52256825884/artifacts/18033568980) `WBD-Windows-x64-H3310WinXDP-WinDivert.zip` 13,927,749B SHA256 a562640f56c1512796ed3013308c4418fc69b9ba926efdabdd1be431f5d48cd5, 24 file hashes exact.

## Hosted representative paired comparisons

Same-runner 60s, two bulk TCP flows, 400ms RTT GE5 Normal Off or GE20 Fixed6, actual direction named, all XDP/Divert bulk SHA/EOF exact and native owned Stop. Win CPU = process CPU seconds per GiB actual delivered. Driver TX/RX success refers to kernel acceptance and returned bytes, not claimed physical transmit. CPU/WSL confounds remain explicit.

| Mode / direction | XDP Mbps | Divert Mbps | Win CPU/GiB XDP→Divert | Selected quality/confounds |
|---|---:|---:|---:|---|
| Normal Off IPv4 UP | 52.83 | 106.65 | 46.55→60.06 | internal5.43→5.95%, UDP167/188→212/205, voice P99~833→890ms; another runner XDP-only265.06M shows extreme baseline variation; no general throughput-superiority claim |
| Normal Off IPv4 DOWN | 127.21 | 118.53 | 22.35→37.23 | internal4.817→5.010%, UDP162/164→179/184, voice P99~846→838ms; direct no loss, no core pressure |
| Normal Fixed6 IPv6 UP | 288.83 | 236.56 | 17.64→35.45 | internal3.313→0.162%, UDP98/113→55/14; Divert TX peak94.59%, core≥95 five intervals, direct XDP one missed packet |
| Normal Fixed6 IPv6 DOWN | 186.81 | 154.39 | 21.87→37.26 | internal0.207→0.539%, UDP22/133→28/106, direct P99 14.30→5.39ms; no confound flags |
| Game4 Fixed6 IPv6 UP | 90.03 | 99.17 | 56.36→90.14 | UDP1/0→163/232, voice P99~465→664ms, direct XDP P99 79ms/one loss vs 11.55ms Divert and Divert core pressure; no clean throughput win |
| Game4 Fixed6 IPv6 DOWN | 43.47 | 31.93 | 98.44→235.08 | UDP0/0 both, voice P99 422.9/422.6→452.9/431.8ms, internal0.0265→0.0498%, direct no loss GE~19.9% both, no sustained ≥95 CPU |

Evidence initial final run [52258044453](https://github.com/lly8666/wbd-next/actions/runs/52258044453): three complete real paired jobs with both rc0 but historical disabled-client H3299 observer incorrectly insisted on STOP on XDP baseline after business; locked stock SYS temp cleanup also irrelevant after actual owned Stop. Immutable true business artifact Normal DOWN 18035296098, Fixed UP 18033764884, Game4 DOWN 18034948015. Three XDP-first jobs had completed first arms but not actual paired counterpart; excluded from pair effects. Only these incomplete pairs rerun after fixture correction [52259701971](https://github.com/lly8666/wbd-next/actions/runs/52259701971), all three Actions green, Normal UP18035202347, Fixed DOWN18035671585, Game4 UP18036046462. No repeated complete pairs or short modes. Fixture kept Windows sender default off, Linux server sender on, no H3307 negotiation; direct underlay probes bypass outer-only TCP GE. Historical 35s initial exact e46 backend [52255967666] actual IPv4 Normal Off UP73.42/DOWN168.96M, four exact flows/Stop, only post-business XDP ring assertion failed; no extra rerun for those.

## Functional coverage

Four additional exact 35s real Divert short scopes in initial final run all Actions green, exact SHA/EOF and Stop: Normal Auto IPv6 DOWN195.59M (actual WSL-owned hostname `v6.outer.example.test`, physical bound selected resolver IPv4 UDP and IPv6 peer, `source=physical_bound_socket_dns_AAAA`, artifact18035695423), Game2 Off IPv6 UP96.21M (18034921875), Game2 Fixed6 IPv6 DOWN43.93M, Game4 Off IPv6 UP41.78M. WinDivert native actual RX/TX receipts positive, uncertainty0 on all valid arms. All seven mode products have actual Divert business; these short scopes not A/B.

Conclusion at 6209: usable compatibility, not a WinXDP performance replacement. Ordinary Normal Fixed throughput about 17–18% lower on these samples, per-unit CPU higher; Game four-lane high-PPS costs especially visible. WFP stock kernel processes each packet and does not expose XDP physical ring credit. No user security setting changed or physical NIC qualification. H3310B tests one shared exact RX filter and Game ready-only mixed-lane TX batch to further reduce software work; no broader complexity or default change.

```feature-impact
{"kind":"updated","ids":["windows-native-transport"],"reason":"Archive exact H3310 explicit WinDivert product build and actual seven-mode scope, six paired performance comparisons and confounds; no auto-default or physical AX200 claim."}
```
