# H3285 native Health progress and release fixture isolation

Base: central experimental branch exact `23b2da559b72cb0e5fc36a3374edb0bccaf786c1` (H3284).
Incident: a Windows Normal Fixed profile4 client on historical shipped H3280 had near-zero upload as reported by the user; a same-generation authenticated retirement control was received after the server's 90-second no-authenticated-inbound deadline. Original Win driver Stop showed 417047 publishes and 417047 completions; ingress_full referred to inbound Middle TCP, not uplink TX. One end-of-session snapshot cannot prove a TX completion deadlock, physical underlay blackhole, or exact last authentication timestamp. Similar symptoms had also occurred historically with the older Npcap owner. No source incident logs, credentials, or network endpoints are published here.

## Selected source repair contract

- Win native Normal/Game: an actually due authenticated Health or retirement control gets one real available credit before ordinary fresh DATA/FEC; no always-reserved slot and no change to the existing control period. Existing AEAD/PN, copied-prefix and Stop ownership preserved. Genuine zero-credit/no-completion-progress is rechecked at a bounded 100ms, not ordinary idle/positive-credit polling. Check real NEED_POKE while retaining the single existing asynchronous completion wait; no invented credit, cancel-and-rearm loop or second send worker. An actually copied retire or authenticated peer-retire commits terminal old-generation Stop. Fresh authenticated evidence can cancel an **unsent** stale retire.
- Linux/Android Normal both roles: publish already authenticated RX batch before cosmetic outer ACK, not raw TCP ACK as liveness. Re-absorb authenticated evidence and use fresh monotonic time before sealing an intended retire; actual copied retire remains terminal. A genuine due control obtains a synchronous control-only true-credit turn, otherwise old source/FEC loans and quotas remain. Explicit no-credit and real driver errors are distinct, original bounded retry cadence maintained.
- Linux/Android Game both roles, and Windows Game client: shared Health policy; actual credit before sealing, original cold exact-lane proof, steady actual failed attempt can move to another active lane; no new Game retirement wire format. No extra FEC data, protocol security weakening, arbitrary 90-second extension or application idle-as-authentication.
- Sparse health TX driver acceptance and unique authenticated RX evidence are logged separately. TX-copy is not remote receipt; completion is not physical NIC delivery. Ordinary hot DATA does not execute health-specific diagnostic formatting or atomics.

## Release versus lab

See [fixture audit](H3285-FIXTURE-ISOLATION-AUDIT.md). The previous Win/ARM packaging used explicitly test-only Rust features; clean release links the necessary product ABI without them. ACK experiment mode requires a probe build and an explicit supported selector; OFF, unknown, empty and 0 do not enable it. Stage/head witnesses, jumbo pause injection and Win dedicated download diagnostics are isolated from release. Original explicit experiment artifacts remain separately available; selected production defaults and rollback controls remain.

## Source selection

- Windows native code: exact selected source `641e4cfc68dc74e32152ca2fd8e7180de55c7521` (targeted tests separate).
- Linux/Android native code: local selected changes through 3eabb73475f3e3b860ac3a1a9303ef6a70b87641.
- Audit changes through 27c3ce8cb1e902edd9203b8d749d57187abba3fc; overlapping Win download guard uses stricter Windows selection.
- Independent Windows native MSVC/XDP SDK1.4 compilation and targeted owner/unit test [51941544297](https://github.com/lly8666/wbd-next/actions/runs/51941544297) SUCCESS, 12 Rust tests + one C++ same-policy oracle (source 641e4cfc). This is not no-probe complete release or actual network. Native actual cross-platform build/business and package qualification pending the frozen combined SHA. No blanket performance or physical-edge assertion; no incident root-cause reproduction is claimed.

```feature-impact
{"kind":"updated","ids":["idle-rotation-keepalive","generation-stop","windows-native-transport","linux-raw-tun","game-lanes","dual-rust-tcp","arm64-targets","android-root-client"],"reason":"Protect genuinely due authenticated native Health with actual carrier credit; publish authentication promptly and recheck retirement; bounded WinXDP progress recovery; isolate test-only probe interfaces and measurement tools from real release artifacts/disabled state."}
```
