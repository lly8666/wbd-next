# H3054: WinXDP Generic optional RSS kernel fixture
Status: design and API anchors verified against upstream v1.4.0 d372b52577a724e04fa4c06acb90bbfa4719fc25; kernel A/B has not run. This is for an existing authorized isolated driver lab, not user or production machines.

## Admission
- Compare approved package provenance and Code Integrity policy without changing policy. Hosted Windows SignTool /kp gate: run 50248581433 (official signed stock passed; exact modified candidate signed only by temporary WDKTestCert was rejected). No candidate driver was loaded.
- Obtain a candidate and functional test drivers accepted by an authorized lab's existing policy. Do not relax the Windows runner, load a blocked package, or replace any real user NIC driver. The published functional test download does not turn a custom driver into a production-signed driver.

## Kernel fixture
- Start from upstream's functional miniport (FNMP) with a unique disposable virtual NIC bound to WinXDP Generic. No real user interface or external peer.
- Use existing functional test helpers in test/functional/lib/tests.cpp: MpOidFilter/FnMpOidFilter, MpOidAllocateAndGetRequest, MpOidCompleteRequest/FnMpOidCompleteRequest (the helper explicitly takes NDIS_STATUS). Upstream already uses OID_GEN_RECEIVE_SCALE_PARAMETERS QueryInformation on FNMP. Verify volatile test-driver namespace and rollback in the lab.
- Isolate each build and test case so the Generic provider is opened fresh rather than reusing existing queue-0 state. Negative fault: pend the exact optional Generic RSS capability QueryInformation or parameters QueryInformation and complete with NDIS_STATUS_INVALID_OID; for parameters distinguish size probe and subsequent data query. Observe exact completion ID and native status, compare stock fail to patched Bind success; also run clean RSS enabled and unrelated access-denied cases. Do not spoof an interface type or apply blanket OID suppression.
- After successful Bind, actually initialize rings and Activate. Exchange isolated IPv4 and IPv6 test frames in both directions against an owned peer or upstream FNMP RX enqueue/TX capture interfaces. Verify header families, payload markers and no cross-flow changes on the private test leg. Tear down program/socket/peer; verify fresh Bind after restart, default queue or unchanged supported RSS, and no leaked reservations. Keep control receipts hash-linked to each exact source and driver.
- A virtual Ethernet fixture tests ordinary NDIS Generic behavior and recovery, not AX200 Native 802.11 framing, on-air delivery, Win11 28020 user networking, or hardware QoS. A matching physical lab must prove the latter with trusted candidates. Source-based ASan/UBSan mock cases passed run 50247695867; they are not substitutes for this kernel test.

