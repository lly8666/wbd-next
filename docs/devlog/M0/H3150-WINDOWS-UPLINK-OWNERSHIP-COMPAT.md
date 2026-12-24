# H3150 — recorded WBD uplink compatibility

User can select and use an existing external switch but gets "交换机所有权标记或宿主共享已变化，未删除" on reconfiguration/removal. The previous WBD bridge coupled editable Notes and host sharing to already-recorded ownership. Selection alone is not ownership; the current and historical standalone tools persisted precise WBD transaction identities.

For a WBD-owned switch with recorded GUID, name and external link, use those stable facts instead of treating editable Notes/AllowManagementOS as immutable identity. V2 retains exact external target comparison; V1 without a target snapshot requires the original marker or a verified unique direct physical adapter match. Marker still required to resolve a creation interrupted before an ID was written. Apply still requires a usable host-shared exit. Undo can remove an exact idle recorded switch if host sharing is disabled and its host adapter is absent; actual guest attachments, unrelated host adapters/changes and mismatched physical target remain untouched.

Integrated tool now recognizes a valid standalone WBD transaction in its historical registry namespace when no current transaction exists, finishes it in that original location and resumes the recorded adapter. Current namespace has priority. Read-only selection of a borrowed switch still does not acquire deletion rights; no inferred ownership by switch name alone. No changes to protocol, WBD engine, driver, networking policies, or user host.

Acceptance: real Windows PowerShell hosted receipt regressions plus simulated transaction cases for changed Notes, existing switch reuse, host sharing off, V1 compatibility, physical retarget rejection, and legacy/current registry namespace separation. Actual compiled helper read-only qualification; package contains previous H3147 unchanged WBD/driver bytes and a newly compiled helper. No physical AX200 manipulation.

## Qualification

Product `0d5482bcfa0cf211b0f98538fb86290d623e78d4`; [Windows Actions 51536341112](https://github.com/lly8666/wbd-next/actions/runs/51536341112) PASS. Hosted PowerShell H3149 regressions 7/7 and backend cases 24/24 passed. Specifically, same recorded switch with blank Notes reconfigures without creating a second switch and removes, retargeted switch is not removed, disabling host sharing permits deletion of an idle recorded object, V1 direct physical target with absent Notes is accepted, current and standalone registry transactions stay in their own namespaces. Compiled helper real read-only UI/adapter/HCN self-test passed; no real external switch created/deleted.

[Artifacts](https://github.com/lly8666/wbd-next/actions/runs/51536341112/artifacts/17747576568):
- Full WBD-Windows-x64-H3150.zip, 13,532,038 bytes, SHA256 `cd3a4b46227dc08ce88ab540528f77b889f69a7fe0ff72eb47922de571d3ae3e`.
- WBD-Uplink-Setup.exe 119,296 bytes, SHA256 `22423dc81743b20db7ed6c1dee204812b381637ecaa7fe649b117d2367775680`, x64, unsigned like original.
- Independently matched all 19 manifest files; 18 non-helper files exactly match H3149. Original H3147 product source retained for GUI/engine/driver; helper source recorded separately. Official driver signatures reverified. Close WBD and helper and use the replacement executable in H3147/H3149; keep original settings and records.
- Reported log PLAN029_H1703_UDP_IF_READBACK_PASS is a normal success from `crates/wbd-platform/src/windows_direct_udp.rs` on the socket's IPv4 IP_UNICAST_IF readback before connect: requested and observed interface 11, length 4. No transport change in this revision.
