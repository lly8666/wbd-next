# H3281 A4: independent local configured outer TX ceiling (Linux/Android native Normal + Game)

Base `0e9fa72486981273730217dc2af34055183e8489`. Confirmed Normal/Linux original owner route budget used kernel route/interface MTU, peer SYN MSS and peer receiver record limit but omitted local configured outer MTU. Local advertised SYN MSS is a receiver constraint, not a sender ceiling. A server configured outer1400 on route1500, peer MSS1420/peer receiver limit1420 could seal a 1420-byte record, i.e. IPv4 outer1460. M4 observes kernel route and therefore does not restore the configuration ceiling. Old Normal startup padding setter constrained only optional padding room.

Implementation `b4c4a1c08a194e15b707607eca79dcec716b4ce4`:
- ProtectedScopedOwner persists a private one-time local configured outer TX limit (same value permitted, changed generation required), bind only active authenticated Detach owner before native workers via existing original-Go cold Normal setter. Both Normal budget observation paths now take configured cap ∩ actual route/interface MTU ∩ peer MSS ∩ peer record receive limit. RX cap, wire format, TLS limits and M3/PN unchanged.
- Original Go Normal client/server already pass nonzero configured outer MTU to cold setup regardless of padding mode; actual production CLI Linux/Android outer default nonzero. Game cold bridge now calls existing setter even when padding Off, the native Game adapter retains configured outer cap and actual minimum across every initial lane, independent TX wire and TX business bound. Game source offer, native drain seal, padding, Health respect TX-only cap. Existing Game RX/auth/FEC identity unchanged. The A1 shared route metric must be populated from precisely the same actual business MTU passed to native owner, not Go outer setting or receive cap.
- Windows Normal and Game already bind configured/actual physical outer TX cap in protected Wintun/native route setup, using peer MSS and authenticated directional limits; no duplicate changes. Existing Game hot lane-rekey dynamic route behavior is outside this task, no additional rekey changes.
- Two isolated cold setter hunks in `v4_embedded_go.rs`; integration must merge those hunks with independent A1/A3 modifications rather than copy entire file.

Exact focused native compile/unit [51921577237](https://github.com/lly8666/wbd-next/actions/runs/51921577237), job160529807092, 3/3 PASS under `m0_v4_probe,m0_v4_embedded_go,m0_fec2_owner_probe,fec2_product_record`:
1. IPv4/IPv6 directional local configured, kernel PMTU, interface, peer MSS, receive cap minimum; no cap legacy test.
2. Game true native TX budget does not narrow RX.
3. Game Fixed6 actual source and parity records fit smaller TX-only record wire cap (1260), no FEC grade change.

First test compile [51921440372](https://github.com/lly8666/wbd-next/actions/runs/51921440372) failed due Health guard mistakenly placed in Windows candidate method, corrected exact source above, reran once passing. No additional business matrix or physical NIC/Android tests here; real Go bundle and cross-direction mixed MTU actual integration validation remains required. No central mutation.
