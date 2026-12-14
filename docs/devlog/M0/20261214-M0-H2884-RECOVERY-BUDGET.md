# H2884 — repeated eligible head Recovery budget

The measured 18.706s tail is consistent with 0.591804s × 31 + roughly one RTT; no physical outage attribution. H2814 benefit and H2831 mixed evidence preserved. Keep mode 1 exactly as existing first-RTO single extra probe. Mode 2 reuses current head-only Recovery and native attempt receipt, at SRTT+max(4 RTTVAR,200ms), up to 8 extra sends per eligible original RTO interval (including repeated RTO). Existing SACK tail, same current head, loss state, cwnd/credit, actual receipt, fallback deadline and ACK cancellation semantics retained. No new scheduler, no window-wide retry, no default change, no raw alternative. Independent IID bilateral loss illustration 0.36^5 ≈0.605%; GE burst and FEC mean this is not an empirical estimate. Exact seeded stream + native same-host TCP300 ARM Auto GE20 down OFF vs 2 and x86 Fixed GE20 down 1 vs 2, capture retransmission and application tails, throughput, CPU/GiB. Not yet verified.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp","linux-raw-tun"],"reason":"Extend existing opt-in recovery opportunity budget and synchronize carrier retirement cards; default recovery remains OFF."}
```
