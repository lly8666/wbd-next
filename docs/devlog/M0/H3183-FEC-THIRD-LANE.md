# H3183: independent parity math lane (opt-in)

Compared with unchanged H3176 baseline, on Linux Normal Fixed6 P2 with A owner helper and at least three allowed cores, `WBD_H3183_FEC_HELPER=1` selects the existing bounded asynchronous FEC tail encoder on a third distinct CPU. The owner helper stays on its original CPU. No new repair policy, wire format, lifetime, staging, M4 prefix or default. Existing B remains unchanged. `WBD_H3183_FEC_PROFILE=1` separately measures rotating 1/32 thread CPU/wall samples for packed source preparation, quantum generation and callback (nested sealing, not algebra); emitted at Stop. This is diagnostic and does not affect scheduling. Exact dual-ISA and actual matched workload qualification pending. A third helper that cannot finish existing repair deadlines is not a candidate for default.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Optional third distinct-core existing bounded FEC tail helper and diagnostic math timing only; no wire, FEC policy, M4 or defaults changed."}
```
