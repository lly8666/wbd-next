# H3358 — Game local terminal recovery, Android native rotation and real local IPv6 display

Date 2026-12-31. Base H3357 `5070b873f8b47f5175af37b8058d21e4176d8d95`; source A `b6cc4fdb56616269a60d8e3add4df2def8a485cf`, selected source B `623411ca5eb66c6e839efdea908094eaec7e2319`. B adds actual cold candidate no-owner Close/abort fencing and exact route Stop wrapping to A; Java and Rust sources unchanged from A, successful Game paths unchanged; no material Windows change. Select on the existing experimental integration branch, main unchanged. No new tunnel wire, FEC/BBR/RTO, route authorization, or general setting default changes.

## 1. Shared Linux/Android Game worker terminal

Game2/4 original native `GameKernelOwner::is_live` read only stop flag. Normal documented H3357 residual was similar. Some actual Game TX/RX worker fatal exits (e.g. poisoned lock direct break) could end the worker without setting stop and leave Go's existing M4-alive polling falsely live. Additionally, old Stop loop returned immediately on first panicked join, dropping later unjoined handles and skipping actual fences. Fix:
- native real local shutdown/finished owned JoinHandle is distinct from actual authenticated peer-dead; existing private bool ABI retained, exact local status (0 live / 1 authenticated peer-dead / 2 local stopped) used in Go client and server. Existing one-second monitoring, no per-packet overhead or added poll worker.
- all original owned RX/TX/ingress joins always consumed; a joined panic logged distinctly, then real TUN/raw/adapter fences still required. Poisoned/unconfirmed ownership/resource drain fails exact Stop; never assume a successful cleanup from a missing receipt. Existing auto-IP owner supervisor reconnect after exact prior Stop, server retires only corresponding group.
- standalone legacy manually fixed-IP Game CLI retains historical single-owner behavior (not silently made automatically reconnecting); public Android original root argv is auto-IP, and default Linux client path is auto-IP.

True native thread spawn/exit/panic test and Go status distinction test on x64/arm64, no production probes. In addition, real Linux RAW path interruption Game2/4 Fixed6 [52900221592](https://github.com/lly8666/wbd-next/actions/runs/52900221592): link/address/route removed ~3s, physical IPv4 .2→.3, same client process, same virtual IP and existing UDP socket, Game2 READY in3.266s, Game4 READY3.371s; each before25/25 after25/25, old native group exact Stop after real grace, both final Stops and TUN cleanup. Deliberate outage0/15; boundary recovering Game2 55/56, Game4 96/97. Actual whole-group path reconnect proven; no natural unexpected worker termination was observed, Rust/Go unit verifies that separate classification. Evidence H3358-LINUX-GAME-PATH-ACTUAL.json.

## 2. Android timed lane changes

Original visible 0/5/15/30-minute setting previously performed timed **Java whole owner Stop/relaunch**, even when healthy. Reuse existing original-Go native `--rotation-interval=Nm`: **Settings → connection maintenance → scheduled lane rotation**, default0 disabled, same persisted profile value, no unsolicited nonzero enable. Java route/network-change recovery snapshot independent; no retained credentials just for periodic rotation. No additional Java timer/thread or native scheduler, no protocol change.
- Public Root app and Root system TUN use auto-IP. Normal Off/Fixed0–6/Auto use original native A+B reauthentication on same process-owned TUN: actual B remote M4 proof before route promote, old native generation 10–20s receive grace and exact Stop.
- Game2/Game4 Off/Fixed0–6 reuse existing native selected-slot TLS-authenticated rekey, same group/TUN, unaffected siblings. Important: unlike recent strict WinDivert H3357D design, Linux/Android native selected-slot RX old handle is exactly swapped/joined at native cutover; the 10–20s **Go cold old tuple** grace is not old native AEAD RX grace or independent B bidirectional M4 proof before promotion. No unrelated Linux Game architecture rewrite; actual Android ordinary-app continuity measured. Hidden DeviceVPN preview remains its existing unsupported Game/rotation scope (not made a new visible supported mode).
- Corrected diagnostic `unaffected_sibling_lanes` to n−1 for Game2/4, not hard-coded3. Existing numeric/current host selection and path owner unchanged.

A real Android stock Wi-Fi x86_64 original native RAW client + ordinary unbound app UDP echo 20s diagnostic rotation interval/0 jitter, 120s at actual 50pps, 128B, no imposed line loss, original parameters/no probes [52900621580](https://github.com/lly8666/wbd-next/actions/runs/52900621580):

| Android Game actual | Echoed/sent | Actual selected turns | P99 RTT ms | Native group/PID/TUN |
|---|---:|---:|---:|---|
| Game2 Off | 6000/6000 | 6 | 2.079 | same |
| Game2 Fixed6 | 6000/6000 | 6 | 2.581 | same |
| Game4 Off | 6000/6000 | 6 (all four slots) | 4.458 | same |
| Game4 Fixed6 | 6000/6000 | 6 (all four slots) | 4.875 | same |

24,000 unique echoes, zero missing, 24 exact matching server slot rotations, no continuous delivery hole, no native group rebuild; mandatory actual inner TUN/PID identity and native join/Stop, final kernel TUN removal. Game4 Fixed6 had three reported internal FEC conflict/failed events, not inferred business drops. Old fixture tail expected mixed server remaining flow count to be immediately zero at intermediate final cold tuple grace despite actual process Stop/cleared TUN; overall A jobs red, independent actual business/rotation gates verified; do not label old run strict PASS. See H3358A-ANDROID-ROTATION-ACTUAL.json. A Normal Auto also had 6000/6000 zero missing, six actual B promotions, same PID and TUN; old fixture expected absent legacy mixed-server M2 aggregate marker. A Normal Off and Fixed6 discovered a real failure below.

## 3. Actual cold candidate rejected while healthy old owner survives

Accelerated Android Normal Off/Fixed6 A rotated with existing server/client independent 10–20s grace. After an otherwise successful old-generation retirement, the next candidate could arrive while server previous protected epoch was still reserved. Real server `protected_epoch_reserve` admission reject with client `PROTECTED_REPLY_FAILED class=POLICY_REJECTED` before a new native owner was created. Incorrect wrapper translated `V4LinuxClientProduct.closeLocked` no-owner `ErrAdmissionUnsupported` into `native-stop-incomplete`; same-process supervisor unnecessarily tore down healthy active link (ordinary app ENETUNREACH); evidence two exact raw logs preserved. B:
- both native owner/session absent after failed admission = safely never-started product Close idempotent success, no network cleanup / no TUN touch; exactly one populated remains inconsistent error.
- authenticated prepare commit failure verifies actual native abort result; preserve handle and typed failure if abort cannot prove cleanup, avoid hiding uncertain owner as no owner. Shared Game abort path likewise retains actually uncertain handle; failed hot candidate can't bypass true Stop fence.
- add missing exact native Stop fence to route activation error. No arbitrary sleep/longer timing to mask problem.
- real constructed never-started product Close twice/no acquired TUN/no cleanup and partial-state fence test on both Linux arches.

B three representative Normal modes with same accelerated actual Wi-Fi business [52901920941](https://github.com/lly8666/wbd-next/actions/runs/52901920941). Fixture correction only historical mixed server outer repair readback (actual owned server PID's allowlisted CLI policy and existing real client readback mandatory, optional actual server marker if emitted); exact B proof/Stop/TUN/ordinary app gates still mandatory.

| final Android Normal actual | Echoed/sent | Successful B promotions | P99 RTT ms | result |
|---|---:|---:|---:|---|
| Fixed6 B | 6000/6000 | 6 | 2.271 | strict PASS |
| Auto B | 6000/6000 | 5 | 3.289 | strict PASS |
| Off B (bounded retry) | 6000/6000 | 6 | 1.793 | strict PASS |

In Auto B, actual generation4 candidate **was rejected again**, logged class=other with old_untouched=true, retained same healthy TUN/PID/business, then successful gen5/6/7, proving the actual prior teardown defect remedied rather than merely increasing rotation interval. Off first B attempt failed pre-product ordinary app foreground-focus qualification, not accepted as product evidence; one bounded retry [52903021858](https://github.com/lly8666/wbd-next/actions/runs/52903021858). Retry strict PASS, all six actual B promotions and final exact Stop, same PID2640/TUN19/socket. Across four Game A actual representative tests and three Normal B strict tests: 42,000/42,000 unique UDP echoes, 41 actual selected turns/promotions, zero missing. A Game job tail remained red as documented; no claim that all seven whole jobs passed.

## 4. Android homepage local IPv6

Old display reused actual outer-transport eligibility and thus discarded Wi-Fi commonly link-local assigned IPv6, showing 未分配; separate selected non-default physical network address changes weren't always refreshing default-only callback. New `LocalIPv6Display` explicitly labels assigned link-local/ULA/global/unavailable tentative or conflict/deprecated/temporary scope; exclude unspecified/loopback/multicast and NAT64 synthetic address; no change to true native IPv6 source authority or route/peer checks. Real physical Wi-Fi/cellular/Ethernet callback with existing coalesced UI refresh; keep selected picker identity over mere address/MTU changes while strict native identity remains. No claim that link-local is publicly reachable.

Actual **same signed A APK** (Java byte-identical product sources A→B) [52901201358](https://github.com/lly8666/wbd-next/actions/runs/52901201358) strict PASS: fresh0, save5/15/30/0, each force-stop/relaunch and named profile reload shows saved values (first run rejected duplicate identical real save confirmation nodes; corrected *fixture only*). Real selected Wi-Fi wlan0 actual stock Android LinkProperties and independent kernel NIC `fe80::378f:e63:1d70:245f`, UI exact matching address and “仅链路本地” label. Stock sample had no actual global/ULA or cellular candidate, those actual cases not run; pure Java scope-label tests passed. Cold UI no Root consent, no injected addresses, no external reachability or connected signed-app native claim.

## 5. Existing retry policy (user follow-up, no unrelated change)

- Windows WinXDP/WinDivert authorized previously established session reconnect after actual health terminal or physical path/full scheduled renewal with exact Stop: transient DNS/transport cold timeouts continuously retry at existing default1/2/4/8/16/30s (then30s) until success/user Stop; initial pre-owner original transport timeout has only two additional retries, physical DNS persistent; auth rejection, permanent failures and incomplete actual owned Stop are distinct terminal gates.
- Default Linux/Android **native auto-IP** original path supervisor keeps retrying with existing actual1/2/4/8/16s capped16 (comment previously said 1..30); no finite attempt cliff for transient owner-free recovery. Failed clean periodic candidate with healthy current preserves old route and retries in next scheduled period. Legacy manual fixed-IP option retains its original policy.
- Android UI “切网自动重连” outer Java authorization is a separate path: network stable5s, window30s, max3 attempts, and retry classes limited to specific pre-owner/pre-SYN DNS/route errors. Android default selected-network initial DNS transient retries continuously at1/2/4/8/15s cap, explicit native resolver follows native recovery. H3358 only removed Java timer for periodic lane rotation, not user-selected physical-network retry budget. Cross-platform retry-policy unification is separate suggested work; do not imply every failure or manual/hidden mode already indefinite.

## Exact builds and evidence

A and B native Linux x64/arm64 and Android x64/arm64 release builds passed (A [52900136069](https://github.com/lly8666/wbd-next/actions/runs/52900136069), [52900136099](https://github.com/lly8666/wbd-next/actions/runs/52900136099); B [52901654889](https://github.com/lly8666/wbd-next/actions/runs/52901654889), [52901596741](https://github.com/lly8666/wbd-next/actions/runs/52901596741)). Actual Java profile/IPv6 unit, native real thread terminal+join, Go local terminal distinction and new no-owner Close tests passed. Exact final B Android ARM64 signed package [52902428897](https://github.com/lly8666/wbd-next/actions/runs/52902428897) artifact18304158010, inner APK 9,762,539 bytes SHA256 7ec157af19e43e8e66f4793b5ad13d22bbc72a37b946f856af735585361a3b48, exact embedded native bytes/no probes/v3 signature. No redundant Windows build. Actual test profiles are representative Fixed6 plus Off/Auto sharing same paths; not every fixed grade individually. No physical handset signed app Root consent or low-signal/GE CPU matrix claimed. No strict WinDivert-like positive post-switch proof claimed for Linux/Android Game single slot.

Evidence files: H3358-BUILD-RESULT.json, H3358-LINUX-GAME-PATH-ACTUAL.json, H3358A-ANDROID-ROTATION-ACTUAL.json, H3358A-ANDROID-NORMAL-OFF-REJECT.json, H3358A-ANDROID-NORMAL-FIXED6-REJECT.json, H3358B-ANDROID-NORMAL-ROTATION-ACTUAL.json, H3358-ANDROID-SIGNED-UI-ACTUAL.json. Signed A UI first fixture failure archived. Exact final ARM package ready for authorized real device validation.

```feature-impact
{"kind":"updated","ids":["idle-rotation-keepalive","android-root-client","gui-config-feedback","dns-split-ipv6"],"reason":"H3358 real Game worker termination and exact cleanup, Android native timed lane rotation, actual cold candidate no-owner cleanup fix, assigned local IPv6 display and physical network refresh."}
```
