# H3082 Android Root route availability and mode controls

Start with 0.3080 source 54b352fcbfaeea2bf1b28a89b3a85508b9801b7f.
Baseline 50514693785 on 0328e9f01725e330ec7f74eaf2c160c69473eb3a:
fresh Game2/4 OFF both carried owned TCP, sized UDP and DNS under the
ordinary app. Two consecutive Normal Off sessions passed; the third
Fixed6 was refused five times at existing server epoch reservation before
local Ready. No proof of a failing Fixed6 DATA path or physical handset Game.
Keep original two-generation admission and all original transport behavior.

The early per-app IPv6 rule used one randomized priority slot. A foreign
rule in that slot caused an unnecessary filter-only session even if other
slots were free. Use one IPv6 rule dump to choose the next free slot, retain
the exact choice in the existing owner journal, and keep the same apply and
rollback checks. Old journals still use the original nonce-derived slot.
The test places a foreign rule deliberately in the initial slot and proves
unchanged removal and lookup scope. This fixes the priority case; it does
not claim the user's handset hit it, nor reconfigure a live DNS snapshot.

The experimental package is 0.3082 with its own AppID. Build, kernel and
physical scope are independent. No system VPN, handshake, authentication,
FEC, managed-DNS policy or app IPv6 egress policy changes.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Keep early per-app IPv6 unreachability available when its initial IPv6 rule priority is already used; record exact rollback ownership."}
```
