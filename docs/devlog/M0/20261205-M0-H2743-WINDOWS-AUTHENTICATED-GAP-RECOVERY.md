# H2743 Windows authenticated gap recovery

H2741 exact source e84971b, native Windows and dual ISA builds PASS, business FAIL 10/12. See docs/evidence/M0/20261205-H2741-WINDOWS-DATAGRAM-AND-SATURATION-RESULT.json. Clean and Auto each 4/4; Fixed GE20 2/4. C1 first TX rc3, all 2295184 XDP publishes completed, no RX drop/credit limit. B2 first TX rc6, no authenticated inbound 91.403s; Linux gen1 still sent, Windows delivered IPv4 stayed at 174223 while rejects rose 72687 ->149722; later reconnected. No exact serial trace, no definitive incident attribution. Retain H2741 individual datagram semantics.

Source defect: m0_tcp_unwrap discarded post-Detach seq32 farther than 4 MiB from trusted anchor before M3 AEAD. Subsequent valid records cannot advance a frozen anchor once outside that window. Linux already uses extend_seq32; use same helper, retain original cold boundary, checked extent, half-space rule and existing AEAD/PN/generation acceptance. No wire, FEC/P2, timeout, queue, control, handshake or repair change. Regression seals 3500 real sequential records, withholds middle records, checks invalid ciphertext does not move anchor, valid later record delivered, same ciphertext replay rejected. Serial wrap and half-space unit included. Existing TX error returns gain error-only phase context, no periodic monitoring or recovery.

Qualification: exact H2741 Windows B artifact 15934884626 run 47526546787 vs C same current Linux peer, one same-host CBBC Fixed GE20 120s P2 saturation; native dual ISA and Windows regressions. No duplicate dispatch, no physical/NPF/Game/rotation/default promotion. Recheck failure stage/health, exact crossed TCP/UDP/Stop, directional CPU/goodput, ingress and driver receipts. Then decide service saturation work, not blindly tune ring/copies/timeout. Candidate NOT_RUN.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp","fec-fixed","fec-auto","normal-off","windows-native-transport"],"reason":"H2741 10/12 exact, Fixed GE20 FAIL preserved; H2743 shared serial expansion after Detach and fatal TX phase context, original protocol unchanged, NOT_RUN."}
```
