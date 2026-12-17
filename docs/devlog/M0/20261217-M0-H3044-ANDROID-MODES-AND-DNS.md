# H3044: Android Root normal/Game handoff, network and DNS defaults

Reference product H3043 `7d17adecd`; existing stock Normal-off control
[50073668058](https://github.com/lly8666/wbd-next/actions/runs/50073668058)
only qualified IPv4 Normal off. The latest Android 16 evidence proves an
ordinary session reached UID routing and native ownership, and a Game group
completed lane cold admissions and native loop start then stopped at
DATA_HANDOFF before UID routing. No private phone diagnostics are stored here.

Restore the historical `1a681f159` Android-only dedicated receiver contract
also for Game2/4: each normal or Game original Go cold receiver is private
to one authenticated association, not a shared Ethernet listener. After
actual Go detach and a separately active Rust receiver, retire that individual
Go receive socket. The shared Linux/IPv6 tuple gate, original final ACK and
native Stop semantics remain unchanged. The new dedicated lane from a real
hot replace uses the same existing owner boundary; no feature enables lane
rotation here.

A phone reporting that Normal FEC is connected does not by itself demonstrate
FEC, data, or DNS. Keep ordinary literal IPv4 application TCP/UDP evidence
separate from selected Android resolver evidence, compare Off/Fixed/Auto on
same source, and exercise Game2/4 both supported FEC states before release.
Use private stock Android/Linux L4 fixtures only. Default outer cap and the
TUN-effective MTU are distinct; the Android app now defaults to 1350, with explicit
saved values preserved. Prefer eligible Wi-Fi, otherwise IPv4 cellular.
Preserve system and Private DNS settings; do not claim ordinary UID routes
capture the whole-device resolver or silently change resolver policy.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Restore scoped Android IPv4 receive-owner handoff for Game and qualify connected app DNS, transport modes and user-facing Android network defaults with separate evidence."}
```

## First exact seven-mode result

`67b043c52` run 50079300908 finished 7/7 jobs (3 builds and 4 real
stock business groups). All seven Android IPv4 profiles passed real
ordinary UID TCP/UDP/near-MTU payload and owned Stop against one matching
Linux server build in default shared/L4 per controlled job. This is actual
Normal Off, Fixed1 and Auto, Game2/4 Off and Fixed1, not a claim about every
FEC preset or a loss/recovery benchmark. Android cap 1350 was explicit
for this first run; Linux default is unchanged. Effective inner MTU was
1279 for Normal Off, 1265 for Normal FEC, 1263 for Game Off and 1248 for
Game fixed. Group startup witnessed 2/4 independent old IPv4 Go receive
retirements, not just a connected label. Exact signed stock x86 APK
Save/reopen passed. DNS route and new default GUI checks continue on the
new, separately recorded source.

## Independent AOSP resolver route defect

`f29921929` run 50079986480 and verified typed artifact 17129426800:
actual APK default MTU 1350, Wi-Fi/IPv4 cellular Auto setting, and
Normal Fixed1/profile save-reopen passed; current standalone Android CLI
also read back 1350 without an explicit flag. Numeric App IPv4 business
and exact Stop passed independently of DNS. The actual Android default
system resolver answered A and authoritative NXDOMAIN in the isolated
fixture before, during and after the connection, but the configured
local DHCP resolver got the **TUN lease source during connection** and
the physical Wi-Fi source before/after. The Linux peer is co-located
with that resolver only in this fixture, so the received answer is not
a DNS functionality pass on a real remote server. Retain this as the
route-contract failure. No user DNS address or capture is recorded.

Correct only the unchanged OS-selected, directly connected IPv4
resolver path for plain UDP/TCP 53, if a private owned UID route would
otherwise supersede it. Do not change Android network selection, user
Private DNS/DoT, encrypted DNS traffic, other ports, or foreign rules.
Bootstrap server hostname/DNS remains a separate cold path.

## Exact DNS correction and qualification boundaries

The preliminary dual DNS run 50081416649 (`f24ee8795`) had three successful
builds but never reached either product arm. Preserve it as a fixture-side
incomplete attempt; the safe result cannot prove why. Later scoped
binding verification used two exact independent addresses in an isolated
host namespace, which is not a WBD result.

The selected `LinkProperties` snapshot provides only up to four direct,
selected-link, system-advertised IPv4 DNS addresses while plain DNS is
permitted by the unchanged system/Private DNS configuration. Native
readback revalidates the on-link route and Network mark via the selected
Android Network, adds typed UDP/TCP destination-53 exceptions only around
own WBD rules, and persists exactly those rules in the existing owner
journal. All unrelated applications/destinations/ports and normal Android
rules are preserved. Preflight refusal or read-back-proven rollback
retains the ordinary IPv4 app route without claiming DNS preservation;
Stop requires exact cleanup. The safe APK only records the rule lifecycle
and requested transport mode, not DNS replies or raw identifiers.

The first combined qualification run 50082960993 (`f03858312`) is separate
from all preliminary measurements. It requires cold peer bootstrap over
its independent private authority, post-connect App DNS through Wi-Fi,
TCP on the same resolver address through authenticated TUN, and normal
ownership cleanup in addition to the ordinary seven-mode gate. Actual
physical cellular, Android 16 Root Manager consent and Private DNS strict
server traffic require separate evidence.

## One settings model

WBD Root shows only controls that take effect. Server bootstrap settings
apply to a hostname, not a numeric address. The app DNS pane describes
Android's existing resolver policy rather than advertising unsupported
choices. Transport-specific fields are hidden and not emitted in other
modes. Any profile that carries an unsupported route/DNS option requires
explicit review and saving; existing supported CIDR data is preserved.
The prior CN split button enabled a rejected CN DNS and route combination;
both are removed from the settings path. Current split route mode edits
only supported IPv4 CIDR and local-network exceptions and is independent
of selected-app vs all-ordinary-app scope.

The first native DNS-source build `f03858312` compiled both APK ABIs but
failed the Linux peer assembly before business: a shared parameter parser
imported an Android-only nested package absent from that assembly. The
parser is now std-only; any rootjournal host unit compilation explicitly
copies that exact source in the test step after Linux assembly, not into
the Linux product build. No DNS or FEC conclusion is drawn from the
failed build.

## Wi-Fi resolver regression and tightened qualification

Runs 50083813088 and 50084437261 prove the earlier route failure is corrected
for Normal Off: an ordinary app's A and NXDOMAIN queries reach the actually
advertised Wi-Fi resolver before, during and after the connection. Both runs
read back only the intended local DNS rules and verify exact removal. Fixed1
did complete native TCP/UDP and Stop, including independent peer bootstrap,
but the Normal-Off-only diagnostic guard failed to record its DNS bookends.
Keep those typed incomplete outcomes in
[DNS Wi-Fi path and unresolved controls](../../evidence/M0/20261217-H3044-ANDROID-DNS-WIFI-AND-TEST-GAPS.json).

A same-resolver, different-port TCP fixture now requires the ordinary
Android socket to retain its authenticated lease, both payloads and EOF
to agree, **and** the Linux local alias to see its own expected egress
source. A local unbound Linux socket to the alias actually uses that alias
as source; expecting the Android lease at the Linux-terminated origin
was the wrong test. An independent private Linux namespace reproduced
the same local path and rejected a physical Android-source negative.
A successful DNS response or routing-table readback alone is insufficient.

On an independently isolated stock API35/x86_64 AVD (ordinary shell UID
and SELinux Enforcing), the signed e3f2db4a APK used the original launcher,
Save/reopen, all four tested mode-dependent profiles, full/split and
independent app scope, the single read-only DNS description without
legacy controls, and the IPv4/IPv6 literal vs editable hostname bootstrap
editor. Game4's copy selector requires opening Settings > Advanced
Transport, not a separate legacy page. No Root Manager, app-root Connect
or physical cellular was exercised in the local GUI work.

Run 50086350630 did not reach its product trials in attempt 1: ARM64 and
the exact Linux Go/Rust and DNS host gate succeeded, but the hosted AMD64
runner received a corrupt NDK ZIP before compilation. It is not a modes,
native DNS or GUI failure. Final fixture-only candidate source
327ba039d99d102d9feeacd6bc2bad1ae742e8e3, run 50087743371, repeats the
actual GUI and both DNS arms with all four sourced mode groups. Linux
remains L4 and the Android runtime is still a controlled Wi-Fi AVD,
not a handset or weak-link performance validation.

## Exact controlled acceptance

[Actions 50087743371](https://github.com/lly8666/wbd-next/actions/runs/50087743371)
ran all three original native/build gates and four independent stock IPv4
Android business groups, all product/harness
`327ba039d99d102d9feeacd6bc2bad1ae742e8e3`. The group artifact IDs follow the order
Normal-DNS, Normal-FEC, Game2, Game4: 17131872859 | 17134070998 | 17132152829 | 17133032710. Each ZIP digest and CRC has
been read and the source-locked bounded receipt verified. Six of seven
jobs are green. The Normal-DNS job's process/traffic/DNS checks and
actual launcher defaults and save/reopen are green, but its additional
transport-control visibility assertion was not verified in the hosted
emulator, so the workflow stays red. Independent exact signed x86_64
stock local GUI verification covers that missing evidence; the ARM64
and x86_64 APK Manifest and Java bytecode are byte-identical.

The seven transport configurations cover the ordinary app's end-to-end
TCP 65,573/131,101 byte digests plus EOF, UDP control and near-MTU datagrams,
and both product owners' Stop. Native fixed and auto parity / Game copy
counters are checked without an injected-loss recovery or performance
claim. Linux peer L4 remains the selected tested carrier.

The separate DNS/GUI artifact 17131872859 proves the actually selected local
system resolver received both A and NXDOMAIN from the physical Wi-Fi
address before, during and after both Normal Off and Fixed1; Fixed1 also
proves independent Go startup hostname resolution and authentication.
The same-address non-DNS TCP stayed on the authenticated tunnel and
matched both payloads + EOF at the Linux origin. Owned per-port DNS
rules were read back and exactly removed. The separate exact signed
stock launcher verification confirms one DNS policy, split/CIDR and transport-specific
visibility, hostname-only startup DNS editing, Save/reopen, outer MTU
1350 and the displayed Wi-Fi/IPv4 cellular default.

Independent exact ARM64 qualification APK artifact 17133360560: verified
SHA256 `a45f0eb01cbdca0c6a0f201eed3bd48d29c4f7a598175a48b683ad126e602bd1`, size 8274671 B, matching
native AArch64 16 KiB-aligned PT_LOAD/RELRO, valid v3 debug signature,
`WBD Root` 0.3044, `org.wbdnext.rootclient.modes`. It is a separate
candidate, not a production signature or an existing Root Manager grant.
Neither the running ARM64 handset itself, true cellular failover, strict
Private DNS traffic, nor physical authorization and GUI Connect were run.
[Typed acceptance](../../evidence/M0/20261217-H3044-ANDROID-DNS-UI-SEVEN-MODES-PASS.json)
records the actual business and UI scopes independently.
