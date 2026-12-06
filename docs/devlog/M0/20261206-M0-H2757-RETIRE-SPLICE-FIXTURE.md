# H2757 — actual retirement result and fixture correction

H2756 source b1e1a43 run47653248034, both native builds and core steps PASS; both Normal apps and joined Stop actually complete, then the old functional fixture fails line250 because no WBD_M0_TCP_INFO snapshots were selected. Independent original ZIP SHA256/CRC, raw bytes/hash receipts, eight concurrent connections, UDP, old symbol/CLI absence and bilateral Stop verified on both ISA. Overall FAIL retained and ARM Fixed NOT_RUN. See docs/evidence/M0/20261206-H2756-RETIRE-SPLICE-NATIVE-RESULT.json. No product source change.

Use existing WBD_M0_ACK_PROBE=2 only in retirement Normal test to enable its required snapshots; default parity profile keeps ACK2, same Middle ACK ratio and no ACK3. Preserve assertions. Move existing binary bundle retention before business qualification so exact successful build is reusable if the latter fails, avoiding a needless rebuild; H2756 bundles were not uploaded. Same original H2755 native test intent, no new scenarios, no outer changes.

Parallel caller inventory: Windows single-lane start_native and Game start_game_native both select_rust_direct; production Go m0Plan029RealIPCold sets policy_flags=0 and journal empty. NativeSplitWorker still contains old FakeAllocator/FakeJournal and dispatch to old NativeTcpActor.direct, but actual NativeTcpActor DNS/TCP listener, dns_nat, ClientDnsTcp and internal tunnel DNS source port tracking remain live. Remove old business NAT/relay and FakeIP producer/consumer chain, not DNS/TCP service, raw faketcp/TLS cold code or shared physical socket/UDP. No Windows code change in this fixture SOURCE. No old splice comparison, no main merge/physical deployment.

H2757 SOURCE governance run47654052338 FAIL: feature card exceeded existing 16KiB bound after retaining history. Compact JSON formatting only; all fields/verification history preserved. No native retrigger; actual run47654052381 remains source cc4e5d0b.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"H2756 raw post-delete Normal/native evidence with real fixture failure retained; H2757 uses existing research probe for the selected fixture and requalifies unchanged product."}
```
