# H3040: Android outer IPv6 native owner TX parity

H3039 exact [IPv6 failure receipt](https://github.com/lly8666/wbd-next/actions/runs/50037705006/artifacts/17106993669)
proves private IPv6 path, original TLS/lease, and Linux L4 authenticated
priority/scheduler. Android Rust starts RX and errors before its QoS
readback or owned UID route. Android GoFlow::open_tx explicitly rejects
IPv6; the shared IPv6 data/ACK TX methods currently require Linux L4.
This is not a security policy rejection or an App socket error.

Port only the existing scoped IPv6 presentation TX to Android's authorized
kernel socket, corresponding to the established Android IPv6 cold path.
Keep existing authenticated source/peer/device, IPv6 route and MTU budget,
original wire/TLS/PN/ACK, borrowed batch ownership, and cleanup. Do not
try to force Linux AF_XDP on mobile. Do not touch Linux L4 or Android
IPv4 behavior. Qualify a real IPv6 default QoS Normal4-business case
and a same-source IPv6 high/small-strict case through ordinary App payload
and owned Stop, with exact Android ARM64 build and IPv4 regression; no
assertion of physical handset runtime from hosted results.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Close the observed Android native IPv6 TX availability gap without altering the original protocol, current Linux L4 or Android IPv4 scope."}
```

Product owner patch 9e4425f0b opens the scoped Android IPv6 send FD at the
existing authenticated owner start; the IPv6 destination, same family PMTU
and original scatter/data/ACK remain in force. Qualification source
5e46a3749bfd6264eccadd2ada05e73a01df5d73 started fresh
[run 50039134897](https://github.com/lly8666/wbd-next/actions/runs/50039134897)
for dual-ABI Android and same-source Linux, then fresh Normal4 and the
two IPv6 QoS conditions. The preceding push-arrival catalog run
50039134909 failed on an omitted changed-file declaration (this devlog
was already committed on the earlier DNS-only push); it is not a
native test outcome. Keep the source-bound runtime validation running.

### Device handoff (not yet run)

Actions has signed debug Android ARM64 and x86_64 builds; the Android
15 x86_64 test runs only on an owned private stock emulator. For a
physical ARM64 device already managed by its owner, verify exact APK hash
and use a clean device or the same existing app signer. Do not remove
an operational old app solely to accept an unrelated test signer. Use a
controlled matching Linux peer and one selected test App. The holder
of the existing Root Manager authorizes only their installed app and
presses Start/Stop. Capture the normal redacted application report and
independent peer/ordinary-app TCP/UDP payload + EOF while testing, then
compare the owned TUN and rules before/after Stop. Do not put credentials
or actual private addresses into CI artifacts. This validates root-manager
authorization and physical traffic; the shared emulator results do not.

Historical comparable workflow: host-only ARM64 build and stock
automated regular UI on source 1a681f159 run 45712236931; separate owner
ARM64 reported initial route success and provided diagnostic feedback.
Any user-managed install and Start/Stop stays human. Never substitute
firmware, privilege or policy changes for a successful test.

The first qualified builds passed for both Android ABIs and Linux
compiled. The newly added loopback fixture, not device runtime, failed
before the syscall because its placeholder header was 2 bytes and the
existing raw preflight explicitly requires 40–80 valid-length bytes.
The corrected fixture builds an actual IPv6 header with the existing
encoder, then compares all received header bytes and payload over the
real kernel scatter send with its typed outcome. The product wire,
socket, and normal behavior are unchanged by this test correction.

[Run 50039986973](https://github.com/lly8666/wbd-next/actions/runs/50039986973)
at exact b3b684d72317d047515ef4e010b5203b3bbd88fc passes the Linux
IPv6 scatter ABI test (independent local full linux_batch: 13 pass,
1 historical sch_fq case explicitly ignored) and three fresh stock
Wi-Fi jobs. IPv6 defaults 0/flow-fair and high2/small-strict1 both
authenticate, join scoped RAW/AF_XDP owners, pass authenticated
/32, MTU1369, ordinary unbound App TCP 65,573/131,101 with exact
hashes and EOF, four UDP echoes 2,887 bytes per direction, joined
Stop and exact owner route withdrawal. IPv4 control likewise passes.
Both IPv6 business cases use inner IPv4. No physical ARM64,
default-GUI DNS, signed existing device manager or throughput/QoS
competition claims. Reuse scoped stock tests on the separate H3041
16 KiB carrier-identical artifact before field handoff.
