# H3112 Native first-send batch lifetime

```feature-impact
{"kind":"updated","ids":["fec-fixed"],"reason":"Use one synchronous M1 enqueue/loan queue-age sample for already reserved first sends on Windows and shared Linux/Android client/server; preserve independent deadlines and cryptographic identities."}
```

The observed Windows TX owner stopped after its mixed source/parity batch
expected 11 frozen records and obtained 10. The paired server service reached
its own health timeout and cleaned up the one session. The original field
logs do not record M1 expiry counts; this patch does not assert they establish
the exact trigger. A monotonic-clock regression does reproduce 11 → 10 with
the prior per-record/admission and drain sampling pattern.

Capture one M1 first-send clock in the existing reserved, bounded and
synchronous transmit turn. Apply it to fresh DATA, parity and applicable
in-turn controls until the immutable loan. The existing 50 ms expiry
still applies to work from earlier turns; FEC, health, admission, pacing,
peer replay and real driver completion retain their existing clocks and
semantics. No transfer of PN/SEQ or wire bytes between records, no resealing,
no change to the handshake, record cipher, authentication, FEC math, or DNS.
An unexpected batch invariant failure still uses the original Stop. Game uses
its separate existing Ready/driver owner and is regression-checked, not changed.

Qualification: native Windows mixed FEC controlled-pause regression, the
cross-platform M1 queue regression including stale expiry and next turn,
packaged Windows/WSL Fixed6, Linux dual native x64/ARM64 application traffic
and systemd lifecycle, and an isolated Android emulator with real owned peer
traffic. Physical Android, AX200, real public long-running load and on-device
rollout require distinct evidence.

## Verified release

- Product `2a9c76770bd2a408bd501bcad8907c87cf1119ba`; verification-only harness `2b839e53188347851517661ed7f38a2dcf30a058`. [Original Windows/APK build 50833792636](https://github.com/lly8666/wbd-next/actions/runs/50833792636), [four native qualification jobs 50835282023](https://github.com/lly8666/wbd-next/actions/runs/50835282023).
- [Windows native packaged build](https://github.com/lly8666/wbd-next/actions/runs/50833792636/job/156887588406): real Windows unit exercises the mixed 11-record FEC batch, advances a fake clock by 51 ms, validates original PN/SEQ and peer application bytes, then receives the next record on the same owner. Existing expiry for an older queue entry is covered independently. Original portable WinForms self-test passed 463 checks.
- [Windows → WSL](https://github.com/lly8666/wbd-next/actions/runs/50835282023/artifacts/17451204557): reopened the exact Windows ZIP, selected WSL vEthernet ifIndex 22, used Normal Fixed6/outer IPv4, copied 65,573 TCP bytes out and 131,101 back to exact hash/EOF, and four UDP datagrams each way. Both Stops and Windows route/address restoration passed; the vEthernet itself remained.
- Native Linux [x64](https://github.com/lly8666/wbd-next/actions/runs/50835282023/artifacts/17453271559) and [ARM64](https://github.com/lly8666/wbd-next/actions/runs/50835282023/artifacts/17451804142): real client and server both passed Normal Off/outer IPv4 and Normal Fixed6/outer IPv6 with application TCP and UDP and joined Stop. Actual systemd install, Ready, config/restart, reinstall and uninstall passed on both native hosted runners.
- [Android 16 AVD](https://github.com/lly8666/wbd-next/actions/runs/50835282023/artifacts/17453416209): signed x86_64 APK from the same build; configured Normal Fixed6/outer IPv4 and passed the scoped Wi-Fi downstream test: two UDP sizes, TCP 6,553 bytes with EOF, managed IPv4/tunnel DNS, a late client and actual cleanup/restoration. The IPv6 tether baseline was unavailable. The delivered Android ARM64 APK retains its original v3 qualification signature, minSdk 28; ARM64 physical hardware and default-network transition were not tested.
- Earlier attempts exposed only harness/assembly constraints before reaching these paths: missing already-tracked Linux Go helper subpackages, a legacy static-IP fixture incompatible with the existing authenticated lease requirement, and a packaging SHA check that needed the product SHA instead of the workflow SHA. None required modifying the authenticated lease rule or the product fix after the frozen source.

| Original archive | SHA-256 |
| --- | --- |
| `WBD-Windows-x64-H3112-first-send.zip` | `37b79d2b9bf862ef6769bbb60e07afafda223cb45057d7689035b95f6f2e8c6a` |
| `WBD-Root-0.3112-arm64.apk` | `3b41608c0da7dea29140d05ec75480d563385d872eddfe54b5827197865ad41c` |
| `WBD-Linux-ARM64-H3112-client.tar.gz` | `b6ee00ab4b355b0c1cc4f0fc35d3163e97371a17c34c6123d86e692074e6f211` |
| `WBD-Linux-ARM64-H3112-server.tar.gz` | `0b31d1e88eb4238aa7c7acf1a0ff43be6a50d15ff88d24eb1e892340415472c4` |
| `WBD-Linux-x64-H3112-client.tar.gz` | `902de8645760351c2321f3c5d7e7fa8d9551093c683dbb469f8286f23d24edd3` |
| `WBD-Linux-x64-H3112-server.tar.gz` | `d029dbdbbdf6362cccc6cd3b4e55f4d3b4bb188783fb62d312eca2b72c5068dd` |

No installation on the user's systems, physical AX200/Android hardware, or public long-duration field rerun was performed. WBD Windows executables are unsigned; Wintun and WinXDP driver/catalog signatures verified. The runtime `xdpapi.dll` returned `UnknownError` for its independent Authenticode query but was byte-identical to the pinned original Microsoft 1.4.0 runtime, as were the other shipped WinXDP runtime components.
