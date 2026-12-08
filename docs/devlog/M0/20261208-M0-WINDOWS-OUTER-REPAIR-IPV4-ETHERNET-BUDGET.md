# M0 · Windows Normal v5 outer repair frame accounting

- The v5 route binding provides an IPv4 MTU. The optional repair budget consumes Ethernet bytes (frozen record + IPv4/TCP + 14-byte Ethernet header). In the original Fixed6 GE20 Windows uplink [48046540440](https://github.com/lly8666/wbd-next/actions/runs/48046540440), 68,910 were eligible for a first attempt, 68,876 were abandoned and only 34 were copied. The unchanged 1460-byte IPv4 ceiling was being interpreted as a 1460-byte Ethernet frame ceiling.
- Candidate [a0de8e9](https://github.com/lly8666/wbd-next/commit/a0de8e9fd28dc3506aee6a0f71c51abeece2e579) corrects only that conversion; v4, Windows Game, Linux, TLS, ACK/SACK behavior, priority, FEC, 9% pacing/10% credit and IPv4 construction are unchanged. No change to the independent long inner TCP stall.
- Exact [Windows build 48109338423](https://github.com/lly8666/wbd-next/actions/runs/48109338423) passed `m0_windows_m2_v5_ipv4_mtu_charges_full_ethernet_repair` with native ISA-L and WinXDP. Original ZIP 16190063983 SHA256/CRC and EXE/DLL manifest bytes verified; this is a component/compile pass, not a wire observation.
- The verification uses the same routed Windows-runner Linux L4 dbac peer and fresh output in three independent scenes: Fixed6 GE20 ON, Normal FEC off GE0 ON and Fixed6 GE20 repair OFF, with correct role, shape and existing business/Stop evidence. Windows L2 F/R/K (accepted and uncertain separate) comes from the joined native owner. Because the frozen mixed Linux server has no per-session outer byte receipt, those Linux counters are NOT_MEASURED and cannot be replaced by FEC/L4 counts. No 9% minimum or equivalent TCP repair claim.

```feature-impact
{"kind":"updated","ids":["outer-opportunistic-repair"],"reason":"Windows Normal v5 optional repair records legal outer IPv4 frames at their actual Ethernet-byte ceiling; legacy v4, Linux/Game, policy, defaults and explicitly unmeasured live scope unchanged."}
```
