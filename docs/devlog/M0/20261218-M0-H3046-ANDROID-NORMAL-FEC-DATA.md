# H3046: Android Normal FEC after native ready

Base H3045 Android body a1b26c5d4756eb08c4e94d60cb119ce514f7f142;
H3045 checkpoint dde9e90ee23acda4294613e30595bd9bb97ae96c. Reported on
Android 16: same Root product connects and works in Normal Off; Fixed
and Auto report connected but ordinary app traffic was not observed to work.

The private safe report establishes native readiness in Off, Fixed and
Auto: IPv4 server bootstrap, authenticated lease, native RX handoff,
all ordinary IPv4 app scope, and the tunnel DNS owner applied and removed.
It does not establish completed ordinary app DNS or TCP/UDP, actual peer
FEC requested/applied, effective MTU on that handset, or currently
deployed server digest. Do not infer a DNS, MTU, FEC or security failure
from a successful local route publication. No material from the private
report is uploaded to CI, attached here, or used to contact a peer.

H3045 proved native Normal IPv4 payload independently in run
[50104813783](https://github.com/lly8666/wbd-next/actions/runs/50104813783)
and scoped managed DNS separately. The combination in the report had not
been qualified. This checkpoint exercises the frozen Android x64 native,
original Linux L4 and authenticated A1 package identity in isolated
official API35 and API36 AOSP guests. Independent scope arms use the same
managed tunnel DNS authority, numeric IPv4 app UDP/TCP (small and
near the read-back TUN MTU), actual DNS exchanges, FEC source/parity
counter snapshots at Stop, and exact rule/TUN teardown. Each app scope,
page size and profile is recorded with runtime evidence. APK 16 KiB file
alignment, actual ARM64 runtime, phone Root Manager permission and
physical device acceptance are distinct claims.

No outer transport/handshake/authentication change. No counterpart on an
external network. No fallback which silently discards configured DNS,
loosens ownership/permissions or suppresses failures.

The first dispatch stopped before any jobs because runner context was
referenced at job level instead of at a running step. The next dispatch
launched the actual matrix after correcting that placement and the
private authority import. Separately, the inherited Android feature card
exceeded its 16 KiB bound; the scope text is shorter, evidence is retained.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Document H3046 and compact duplicate scope text under the catalog bound; no executable behavior, CLI, security or default change."}
```

## Controlled counterexample

[50196054066](https://github.com/lly8666/wbd-next/actions/runs/50196054066)
passed all six API35/API36 x86_64 Off/Fixed1/Auto arms under all-ordinary-app
scope and managed Tunnel DNS, including independent ordinary UID IPv4
TCP hash/EOF, four UDP payload sizes through the actual TUN budget,
DNS UDP/TCP and excluded-UID controls, and owned Stop. Android 16 read
TUN MTU 1279 in Off and 1265 in Fixed1/Auto (configured outer 1350);
Fixed/Auto applied FEC on both ends and actively received source/parity
with no TUN injection failure. This does not adjudicate what failed on
the handset or whether its deployed service matches A1. It supports no
production behavior change.

An independently installable diagnostic label requests no new permission
and requires its own existing Root Manager grant. It retains exact
signed-body native and policy payload bytes; only diagnostic Java is
rebuilt. Its sanitized report distinguishes observed outer/inner MTU,
profile requested/applied, native IPv4 intake and FEC decoder/injection
counts; it does not dump addresses, credentials, traffic or raw logs.
[50197010608](https://github.com/lly8666/wbd-next/actions/runs/50197010608)
passed both exact-native APK package jobs and stock API35 x86_64
coinstall/dual-launch with 0.3045 (separate UID, unchanged old profile,
no Root Manager prompt). ARM64 signature and original manifest permission
declarations were independently verified. A matching handset run is still
needed. The separate feature catalog job for the diagnostics commit awaited
this feature impact declaration; its failure is not a business result.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"H3046 controlled Native Normal Off/Fixed1/Auto qualification and additional sanitized diagnostic readback; network, defaults and authorization unchanged."}
```
