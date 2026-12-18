# H3055 candidate: WinXDP readiness checks only the basic socket API

Scope: experimental branch from 0553189d; no kernel driver, wire protocol, address validation, RSS policy, release driver version or routing changes. Installer and GUI readiness now use XSK object creation/close only. This is not proof that a NIC binds. An actual multi-RX-queue owner still requires XSKMAP; failed creation now emits a labeled capability error with queue count/UDP/HRESULT. Single RX queue still uses direct socket redirect. Cold UDP DNS retains its reported queue coverage, rather than being forced to queue 0.

Feature impacts: `windows-network-wal` (no route/ownership change), `gui-config-feedback` (readiness wording no longer claims XSKMAP), Windows WinXDP carrier readiness (basic vs interface-specific capabilities). No old runtime release or AX200 INVALID_OID fix implied. Source scoped test and Windows product Action are separate. No product acceptance or cursor promotion until actual mode receipts.

