# H3097: preserve the old verified Wi-Fi selection alongside automatic sharing

This is an Android Root experiment on
`experiment/m0-win-android-integration-h3085`. No server changes,
TLS/authorization change, FEC change, per-packet userspace forwarding,
or removal of the existing DNS policy.

## Incident evidence and comparison

Two private Android 16 handset receipts from H3096 established:
(1) Fixed6 and the phone's ordinary-app route, native M4 and managed DNS
were Ready; then the shared worker either remained Waiting or reported
its older combined offload failure; (2) in the last repeat, the sharing
worker remained Waiting for 250.7 seconds between its first status and
Stop, never reached Ready. The combined failure did not say which of the
settings, HAL observation or eBPF checks failed. Waiting does not prove
which part of interface observation missed the active hotspot. The
device's owner reports that the old manual version had worked.

The old B117/B118 lineage at [1a681f159](https://github.com/lly8666/wbd-next/commit/1a681f159fbd6eb2bccb9502c76ba415a4ea3aa2)
used the following concrete sequence:

1. [Activity](https://github.com/lly8666/wbd-next/blob/1a681f159fbd6eb2bccb9502c76ba415a4ea3aa2/android/root-app/src/org/wbdnext/rootclient/RootClientActivity.java#L229)
   exposed the Android-reported active tethered interfaces for explicit
   user selection. It did not infer Wi-Fi from an interface name, or
   filter the list by a hard-coded tether type.
2. [Service](https://github.com/lly8666/wbd-next/blob/1a681f159fbd6eb2bccb9502c76ba415a4ea3aa2/android/root-app/src/org/wbdnext/rootclient/RootClientService.java#L493)
   passed exactly the selected name, ifindex and IPv4 subnet in the
   Root command. [Native code](https://github.com/lly8666/wbd-next/blob/1a681f159fbd6eb2bccb9502c76ba415a4ea3aa2/r0/go_overlay/internal/v4productcli/linux.go#L1372)
   prepared hardware/eBPF synchronously and
   [read hardware preference/checked scoped eBPF](https://github.com/lly8666/wbd-next/blob/1a681f159fbd6eb2bccb9502c76ba415a4ea3aa2/r0/go_overlay/internal/v4productcli/android_root_route_android.go#L405)
   before publishing sharing. It did not re-interpret a dump newly
   masked by its own preference as proof of a still-running HAL.
3. It forwarded through the selected link's exact IPv4 route, FORWARD
   pair and tunnel-lease SNAT. Its older IPv4 DNS DNAT layout and optional
   inner IPv6 sharing are **not** imported into H3097.

H3095/96 instead used an app callback, type filtering and an atomic file
read asynchronously after the phone carrier was available. This correctly
allowed the phone to work even if sharing failed, and supported live
interface changes, but lost the explicit known-active input and combined
unrelated gating failures.

## Compatibility design

- Normal UI still uses one Global App sharing switch (all supported
  current/future Wi-Fi/USB clients); global Root System automatically
  follows the system. An optional compatibility button uses the old
  explicit choice of an already-active system-reported interface. This
  pins the exact verified scope for the next connection until updated
  OS membership or interface identity says otherwise. The new DNS rules,
  IPv4 route selection and external IPv6 refusal still apply. No global
  disable of IPv6, firewall reset, VPN service or guessed interface.
- Handle standard global USB/NCM types, tolerate absence of type metadata
  for the **explicit** picker, and recheck a reported device's address
  briefly after late platform updates. Never auto-attach an unknown type.
- Read hardware forwarding status if offered by the existing Android
  callback; otherwise use the verified kernel/control evidence available.
  Configure the reversible preference to block a future HAL start. Its
  changed dump cannot prove an already running hardware HAL stopped.
  If it is active, wait instead of reporting Ready; user can cycle that
  sharing feature once, while the phone tunnel stays online. Restore
  the prior preference on Stop. Never prepend an unscoped ACCEPT or
  disable global eBPF: inspect and pause a recognized attachment only
  on the actually selected downstream, then verify a clear software path.
- Diagnostic events now distinguish active hardware, unobserved
  hardware, preference failure, scoped eBPF failure and DNS listener
  failure. These are route/setup observations, not proof of client business.

Product tested candidate: `ed80402073ca09dccb64e9800126c6d08ad5bbc6`.
The original handset reports are private and not in this repository.

## Build and verification

- [Exact build 50657697732](https://github.com/lly8666/wbd-next/actions/runs/50657697732):
  H3097 separate package `org.wbdnext.rootclient.h3097tether`.
  ARM64 file SHA-256 `f127f702125cffeb4f2fb4f7ea76ba5c37b2ebed40218f6966c3ffc03971d66a`,
  8,996,262 octets, verified independent Google apksig v3, embedded
  AArch64 client and engine, exact product revision. No repack or resign.
- [Stock Android 16 downstream and Linux regression](https://github.com/lly8666/wbd-next/actions/runs/50657788201):
  Linux real-kernel dual-scope forwarding/cleanup and IPv6 block,
  including actual negative and restored positive controls, and
  HAL-preference/active-state unit tests completed. Actual stock Android
  client and ordinary app callback qualification is tracked by the stock
  job. This is not real Wi-Fi radio/USB hardware/ROM testing.
- [Final Android 16 replay 50658438238](https://github.com/lly8666/wbd-next/actions/runs/50658438238)
  passed on the same exact product: the actual product watcher received
  Android's initial hardware state as an ordinary app; a controlled
  active state withheld the explicit sharing slot; a stopped report
  then enabled the hand-picked compatibility slot while keeping the
  original Fixed6 connection up. Global App used an IPv4 outer
  connection and the automatic Root System case used IPv6. Both client
  paths passed ICMP, two UDP sizes, TCP payload/EOF, later-client and
  Stop tests. Global App domain-split queries really used both chosen
  IPv4 DNS upstreams, and Root System tunnel DNS used only the tunnel
  upstream. The test peer's direct physical route to the inner ICMP
  endpoint was disabled, so it could not create a false positive.
- The Android synthetic downstream still cannot supply a local IPv6
  positive control. Do not claim testing of guest-interface IPv6 DNS
  transport, Wi-Fi radio, USB gadget, or vendor hardware offload.
  Linux's actual scoped IPv6 A/B remains an independent check.
