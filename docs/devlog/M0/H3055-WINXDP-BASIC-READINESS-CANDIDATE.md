# H3055 candidate: WinXDP readiness checks only the basic socket API

Scope: experimental branch from 0553189d; no kernel driver, wire protocol, address validation, RSS policy, release driver version or routing changes. Installer and GUI readiness now use XSK object creation/close only. This is not proof that a NIC binds. An actual multi-RX-queue owner still requires XSKMAP; failed creation now emits a labeled capability error with queue count/UDP/HRESULT. Single RX queue still uses direct socket redirect. Cold UDP DNS retains its reported queue coverage, rather than being forced to queue 0.

Feature impacts: `windows-network-wal` (no route/ownership change), `gui-config-feedback` (readiness wording no longer claims XSKMAP), Windows WinXDP carrier readiness (basic vs interface-specific capabilities). No old runtime release or AX200 INVALID_OID fix implied. Source scoped test and Windows product Action are separate. No product acceptance or cursor promotion until actual mode receipts.


Initial validation 50253077760 / 154992937001 passed the targeted source check; stopped before compilation at stale Linux-only Go assembly evidence. Follow-up 50253614109 tests source 5b46170ed554a5bce2edb12341bfb3049ce26161 with three verified Linux-only blob declarations refreshed, the original manifest guard preserved and a verified same-source Linux fixture. No AX200 or USB tether claim.

```feature-impact
{"kind":"updated","ids":["gui-config-feedback"],"reason":"Declare basic XSK-only setup readiness separately from real adapter admission, retaining all existing install and network ownership rules."}
```
