# H3073 Android application path baseline

Product source: H3053 `c1afe13ccd00db8f6c41ab818d98a854dad81686`. No product changes in the comparison.

- [Stock Android UDP/443 fixture](https://github.com/lly8666/wbd-next/actions/runs/50328185260), harness `061d3f0e98a9d72f793c4595fcfc33b2322272ec`: private known-payload UDP/443 is an observation of transport only, not a QUIC test. Compare exact TCP and observed lifecycle on the same laboratory path.
- [Stock Android managed DNS and HTTPS](https://github.com/lly8666/wbd-next/actions/runs/50328309352), harness `68c791ab4babc7bf7cb293f7c9b06082f75ea9cd`: private authoritative A/AAAA, same-endpoint TCP and owned HTTPS. Does not touch third-party services, Private DNS configuration or the handset.
- Separate follow-up: consent-based VpnService integration. Present Android port has no JNI implementation for WbdVpnService NativeOwner. Existing Root transport needs its already-authorized AF_PACKET/raw sockets; the product opens and configures its own TUN today. Do not relax the Root UID boundaries in lieu of a VPN handoff.

## Subsequent receipts and integration seam

- UDP/443 fixture on stock API36 no-MAC L3 completed with real IPv4 TCP EOF, two UDP sizes, L4 peer and owned Stop (artifact 17240687560). No selected ordinary-app route was claimed in that arm.
- DNS/HTTPS initial run rejected the H3053 APK identifier; run 50328787055 reached immutable native inputs, but the replay fixture required top-level tree records in addition to the recursive comparison. The corrected [replay](https://github.com/lly8666/wbd-next/actions/runs/50329230751) is still pending; neither failing run reached business.
- Core helper `4dcd9fd8f` borrows rather than takes the caller descriptor; verifies a named no-PI TUN and hands a CLOEXEC duplicate to the known core owner without changing routes. [Unprivileged component](https://github.com/lly8666/wbd-next/actions/runs/50328641675), [real kernel TUN](https://github.com/lly8666/wbd-next/actions/runs/50328912097), and [Android arm64/amd64 compile](https://github.com/lly8666/wbd-next/actions/runs/50328641182) passed in their stated scopes.
- Development VpnService uses a non-exported consent entry; the service rechecks consent and requires a prepared authenticated lease before Builder.establish. It retains the original descriptor, expects core to adopt a duplicate, and joins/closes on attach failure, revoke or Stop. [Lifecycle CI](https://github.com/lly8666/wbd-next/actions/runs/50329319223) pending. The independently validated boundaries are not an end-to-end JNI/Root peer bridge. Do not distribute as a usable full-device VPN.

Status: handset fault and full-device mode are unverified. Root application behavior unchanged.

## Feature impact

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Add an opt-in development-only Android VpnService session for the existing authenticated Normal Root carrier; default app-scoped Root settings remain unchanged."}
```

- Root optional Normal provider is wired by explicit private session ID, App UID, selected physical Network, verified TLS and automatic lease. Root offers the authenticated lease and negotiated MTU, verifies the returned kernel FD/name/lease/MTU and cancels when the VPN control channel closes.
- Separate development APK waits for real system consent and verifies the Root UID before building the VPN. It retains the system descriptor and requests native adoption over the same private channel.
- The opt-in provider and APK protocol compile/test separately. Full AVD product business, IPv6 underlay, DNS properties, and release readiness remain unverified; no permission changes or default-mode changes.

## Root application cellular question and VPN stage

- The stock AVD no-MAC product control proves original IPv6 outer and inner IPv4 TCP/UDP but neither a framework cellular Network nor ordinary app or DNS. The Wi-Fi v4/v6 A/B keeps the binary, ordinary app UID, AVD, private authority and HTTPS endpoints constant; it cannot prove a modem/carrier condition.
- The native Android launcher only adds direct system DNS for eligible selected on-link IPv4 resolvers when Private DNS is not active/strict; no such exception for CLAT. This is a conditional policy difference, not a diagnosis of the user's apps.
- System VPN business receipt [50333237528](https://github.com/lly8666/wbd-next/actions/runs/50333237528) proves system consent, live OS TUN and Root descriptor acknowledgment, then the product exits before Normal ready. Reuse the existing fixed-field post-auth stage receipt on this opt-in path, including native TUN binding, raw RX and loop startup, without recording endpoints or traffic.

## Fixed system VPN Normal acceptance

[50344838309](https://github.com/lly8666/wbd-next/actions/runs/50344838309), harness 9c7564845, matched Android and Linux product 01f4e1c3d from build 50344756390. Immutable artifact 17248486952 ZIP SHA-256 445d96cabb0603f09398cda6fcfb5e65179c20cc2041a7dcb30c6814bbd5adcb. Stock API36 x86_64 Wi-Fi AVD: consent and real VpnService TUN transfer, native Ready, ordinary default unbound App TCP 65,573/131,101 bytes with exact peer hashes and EOF, four UDP echo datagrams, both exits zero/readers joined/kernel TUNs removed, SELinux Enforcing. The missing Java close marker is not used as evidence. Normal Off, outer IPv4 only; no physical device, cellular/root manager, Game, system-VPN DNS or application compatibility claim. The existing App-scoped Root mode remains the default.

For unresolved ordinary App cellular behavior: the smallest useful physical comparison uses the same handset, build, affected app and target on Wi-Fi versus cellular, changing only the underlay. Under user control, export one safe receipt per arm with timestamp and selected physical address family, Private DNS state, ordinary DNS response category, numeric IPv4 TCP and named HTTPS result. Do not disable Private DNS or assume Wi-Fi IPv6 success proves any cellular path.

The Root APK now has a separate Device VPN preview action and uses Android system consent before its existing Root launch. Normal App action remains the default. Preview rejects incompatible split/rotation/tether and managed DNS configuration rather than silently treating it as system settings. Root APK compile, actual consent UI, and physical-device verification are separate; no DNS success claim is inherited from the independent fixture.

Actual signed Root APK e229d16bf (build 50356191440, amd64 artifact 17253092077) was installed on stock API36 in [50361606217](https://github.com/lly8666/wbd-next/actions/runs/50361606217). Receipt 17256231386 verifies both default and optional buttons, the true Android consent dialog, and no Root/VPN service after denial. This is not the isolation probe APK. Approval plus traffic through this specific APK is not represented by the separate 50344838309 receipt: the standard stock AOSP su command [permits only shell or root UIDs](https://android.googlesource.com/platform/system/extras/+/refs/heads/main/su/su.cpp#88), not the ordinary app UID that launches Root in the product. No replacement privilege component or setting relaxation was applied. Complete product acceptance needs a user-owned, already-authorized device with the supported Root manager (grant on its normal UI), signed APK, and owned server: deliberately select Device VPN, approve Android consent, run the same isolated TCP/UDP checks, then Stop or revoke from Android and validate the default route returns.

Independent IPv6 control [50355910364](https://github.com/lly8666/wbd-next/actions/runs/50355910364), artifact 17254070194, reached explicit OS consent and selected physical link but no observed peer SYN-ACK or TUN; do not infer IPv6 data-path failure from this cold result. IPv4 control artifact 17253452455 passed.

App IPv6 same-product control 50366961665 (artifact 17256798851) passed real outer IPv6, inner TCP/UDP, scoped IPv6 guard and Stop. The optional single-generation system VPN path launched before the ordinary supervisor copied the verified selected source and path MTU into its cold config. Preserve that selected source/budget on the optional path; no wire or route policy change. System VPN IPv6 retest required.

The retest [50372413297](https://github.com/lly8666/wbd-next/actions/runs/50372413297), harness 1d76b18df and exact product 95fc97a674a6f1362e0c92b0a51d394b37651cf7 from build 50372370341, passed outer IPv4 (receipt 17261630394) and IPv6 (receipt 17261171709) on stock API36. Both raw receipt ZIP digests matched Actions metadata. Real system consent, TUN/FD handoff, native Ready, default-socket TCP 65,573/131,101 bytes with matching peer digests and EOF, four UDP echoes, exit zero on both ends, joined readers and removed TUNs. SELinux remained Enforcing. The absent Java close marker does not count as a pass. Only the isolated Normal Off business fixture, not a phone or a positive session through the released Root GUI. No cellular or Device VPN DNS inference.

The corresponding ARM64 product APK is in artifact 17260434306, wbd-root-debug.apk, 8705276 bytes, SHA256 d70f0790a03320c9404c556bd0655c372ffd53a3c0d419b86ebee5e77c07b27e. Build reports APK v3 signature verified, package org.wbdnext.rootclient.h3053, versionCode 3053, qualification certificate SHA256 a6df0dc3ba68aeaa2e6f1a113a71f44e3242872e35df03bf3bb0aaa0542ea250. Same package and version is not a side-by-side install; do not assume the installed certificate matches. No phone installation performed.

The paired field scope reports only show that the ordinary App tunnel reached authenticated Ready over IPv4 on both networks; they do not identify application DNS answers, caching, or the affected application transport. The follow-up uses an owned Wi-Fi reassociation fixture, not mobile data or a third-party application. Candidate authenticated idle interval support applies to the Android Normal path. The scoped software tether owner and Linux regression harness are staged independently from Android activation; not an Android hotspot/USB acceptance claim.

In [50392676419](https://github.com/lly8666/wbd-next/actions/runs/50392676419) verified receipt 17270070338, first and same-link restart passed Fixed6 numeric TCP/UDP, system DNS, owned trusted HTTPS, and Stop. The fixture stopped at STOCK_WIFI_REASSOCIATION before the third product start. No cell or target-App inference. Candidate native Android build [50392753236](https://github.com/lly8666/wbd-next/actions/runs/50392753236) succeeded; custom timer execution and Android sharing not accepted by that build.
The first isolated sharing test 50410955833 failed at Go setup because the standalone harness could not resolve x/sys/unix. No forwarding assertions ran. Retry with a pinned temporary test module. Android ARM64 native build 50406830284 passed separately; no physical hotspot or USB evidence.
