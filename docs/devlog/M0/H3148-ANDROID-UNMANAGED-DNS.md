# H3148: Android opted-out downstream DNS scope

## Problem and evidence

The reported configuration is Root global App scope, with Wi-Fi hotspot sharing disabled. The phone is connected, downstream default gateway DNS works, and downstream explicitly selected DNS servers fail; stopping the phone client restores those queries.

The frozen H3147 product is `62dc741bd9e62e7205d374c563356237a35f1011`. Android API 36 stock fixture run [51524758397](https://github.com/lly8666/wbd-next/actions/runs/51524758397) verified 60/60 ordinary downstream DNS cases (gateway, advertised resolver and another independent resolver; UDP/TCP, A/AAAA; before, unmanaged, managed, released, stopped). Therefore the unmodified stock environment did **not** reproduce the field failure.

Source review found that system DNS priority 8393 selected the local route table for the input mark and DNS destination port, without an ingress interface constraint. The mark was only intended for an opted-in sharing instance. Run [51525684344](https://github.com/lly8666/wbd-next/actions/runs/51525684344) used an isolated, deliberately marked downstream query as the causal comparison. All four UDP/TCP A/AAAA queries to the independent resolver failed during the original active unmanaged session; the packets arrived marked and reached local INPUT, with zero FORWARD and zero resolver requests. Before and after Stop the same marked queries succeeded. This proves a concrete scope defect, not that this mark is observed on the user's physical phone.

## Change

Application/system local DNS retains its existing listener, OUTPUT selectors, DNS policy and stock reply handling. The live tether owner now owns the priority 8393 input selectors only while it owns a selected Wi-Fi/USB sharing interface and a working DNS relay. Ingress interface, existing mark and protocol/port match; IPv4 also matches the downstream subnet. The existing journals remove exact owned selectors before destroying the system DNS local table. Old journal format still reconstructs its original rules for cleanup.

No product wire protocol, authentication, integrity checks, FEC, Windows/Linux client or server behavior was changed. Existing managed DNS and IPv6 policy remain unchanged. Ordinary unmanaged downstream clients retain their original system forwarding. No additional packet processing thread or periodic traffic.

## Acceptance

- Rootjournal package local tests: 74 passed, 13 privileged tests skipped.
- Real kernel/Android acceptance: candidate workflow validates tunnel, physical and domain-split policies separately on stock Android 16, using exact built APK and the frozen compatible peer; verifies both ordinary and deliberately marked downstream requests, actual UDP/TCP replies, phone DNS, live sharing opt-in/release, and Stop cleanup.
- Physical vendor handset, carrier paths, USB hardware and positive downstream IPv6 forwarding require field validation; the stock fixture has no positive downstream IPv6 baseline. No field capture proves the observed phone mark or the sole cause of the reported failure.
