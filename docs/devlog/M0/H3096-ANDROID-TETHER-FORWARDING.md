# H3096: Android Root downstream resume, shared switch and IPv6 boundary

- Tested product candidate: `50d1ab5b041170a016abbf64daa04ddc3def6c67` on
  `experiment/m0-win-android-integration-h3085`.
- Prerequisite incident: the H3095 handset report reached authenticated
  M4 and system/root DNS readiness on Normal Fixed6. Twice it then hit
  `TETHER_AUTO_UNAVAILABLE`, with no downstream Ready event. A later
  session only reached the "waiting for sharing interface" event.
  These fixed-stage data do not identify which inner attempt failed.
  The unchanged server, TLS/authentication, FEC and phone DNS modes
  were not the first observed blockers.

## Reproducible state-machine defect

On AOSP an unmasked, stopped tethering HAL is shown as
`Offload HALs not started`. Once the OS offload preference is disabled,
`OffloadController.dump()` emits `Offload disabled` without printing the
current HAL state. H3095 derived its pause from the first state but
required the first string again in a second sample **after** its own
preference write. Every downstream on this stock transition was refused.

H3096 retains the valid, initial inactive proof for the current, verified
preference owner. It checks that the preference remains disabled and
rejects contradictory or unproved state. A setting alone does not stop an
already active HAL. If an OEM already has a running or unproved hardware
accelerator, the product waits for the existing Android hotspot/USB
switch to be turned off and back on once while WBD is enabled; it does not
silently cut the hotspot or reset the phone tunnel. Hardware and
software eBPF interception are independent; the existing scoped eBPF
pause remains journaled and is recovered exactly.

AOSP reference:
[OffloadController current-state dump](https://android.googlesource.com/platform/packages/modules/Connectivity/+/5760d14c085cbf226c9af605b036074198ee53a6/Tethering/src/com/android/networkstack/tethering/OffloadController.java).
[Public Android 16 tether changes callback](https://developer.android.com/reference/android/net/TetheringManager.TetheringEventCallback).

## Compatibility and scope

- No dependence on names like `wlan0` or `rndis0`, the device's brand,
  the carrier family or the client's DHCP vs static address. The Android
  16 public callback supplies Wi-Fi/USB membership; native verifies
  current device identity and attached private subnet. This captures all
  clients on the reported downstream, not just a remembered MAC, IP,
  manually selected port, or clients already connected.
- Root system TUN always follows verified interfaces. Global App Root
  uses one live opt-in control and otherwise keeps the same worker off;
  changing it does not reconnect the authenticated carrier. Selected
  App and Device VPN use neither this sharing control nor its slot.
- Kernel-only IPv4 forwarding, exact per-port NAT and policy routing.
  Both directions of **forwarded** IPv6 are refused only on managed
  downstream interfaces, including destinations outside the usual
  GUA/ULA prefixes. Router advertisement/neighbor discovery may still
  put a displayed IPv6 address on the peer. Neither outer IPv6 nor
  local IPv6 transport for already configured managed DNS is removed.
  DNS continues with the selected A-only policy/IPv4 upstreams.
- Keep the versioned stop/recovery layout; H3095 journals are not
  interpreted as if they owned the new filter rows. No wide policy flush,
  new global IPv6 setting, new VPN mode or documented change to the server.
- Package Android 16 support is not a statement of completeness across
  OEM HALs or older releases. An older release would need a separately
  tested adapter for observed TetheredState and the system's Wi-Fi/USB
  types; wildcard interface guessing is not a fallback.

## Evidence

- The original private handset diagnostic is not part of the repository.
- [Exact signed APK build](https://github.com/lly8666/wbd-next/actions/runs/50652445443)
  on amd64/arm64. ARM64 SHA-256
  `eb5d2cf398cc911642b334f83a8a479b91914f3d241a8328476330c7cccc58c0`,
  single original APK Signature Scheme v3 signatory independently
  checked. Separate package `org.wbdnext.rootclient.h3096tether`.
- [Linux state and dual-downstream regressions](https://github.com/lly8666/wbd-next/actions/runs/50652643141)
  passed; paired Android attempt stopped at the emulator's fixture Ethernet
  DHCP before WBD was exercised. Neither this nor the earlier spare-TAP
  link failure is a product diagnosis.
- [IPv6 wire A/B in two real Linux downstream namespaces](https://github.com/lly8666/wbd-next/actions/runs/50654112223)
  passed: both directions reached the endpoint pre-capture; both directions
  refused after capture, including an owned non-GUA/ULA destination; the
  unselected sharing port still worked; local IPv6 remained available;
  adding the second port and removing either port left independent behavior.
  Filter counters observed actual attempts; Stop restored both scopes.
- [Exact H3096 stock Android 16 guest and H3085 real server, with an
  independent IP client ingress adapter](https://github.com/lly8666/wbd-next/actions/runs/50654034768):
  under global Root system and Fixed6, native WBD authenticated over IPv6,
  the scoped sharing worker reached Ready, the client got 2/2 replies from
  10.66.0.1 (previously 0/2), completed UDP (47 and 1200 octets) and a
  6553-octet TCP echo through the WBD TUN, and resolved A/empty AAAA from
  its configured policy over IPv4 DNS. The subsequent downstream IPv6
  DNS query timed out. This attempt's ordinary physical IPv6 positive
  control also failed before WBD was started; neither an IPv6 DNS leak
  nor reliable IPv6 DNS reachability could be inferred from it.
