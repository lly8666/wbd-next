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

The exact combined qualification run 50082960993 (`f03858312`) is separate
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
