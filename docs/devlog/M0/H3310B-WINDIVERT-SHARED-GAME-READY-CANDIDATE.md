# H3310B — one actual WinDivert RX port set and mixed-lane ready TX batch

H3310 exact initial/final package 6209fd0613ede3366989737233e1008058401061 implements native L3 compatibility with direct packed TX and GUI; no default WinXDP change. Hosted all seven real modes were completed or pending targeted pair counterparts. All four short scopes Auto IPv6 real DNS, Game2 Off, Game2 Fixed6, Game4 Off succeeded. Game4 Fixed6 downlink same-host H3310 evidence run52258044453 artifact18034948015: XDP43.47 versus Divert31.93Mbps (−26.54%); Windows CPU/GiB98.44→235.08 (+138.8%), no sustained ≥95% runner core, direct underlay no loss, GE ~19.9%, exact TCP SHA/EOF/both owned Stop. Divert consumed 1,359,688 RX packets/423,011 batches (3.21/batch), 1,124,619 TX packets/431,001 calls (2.61/batch), zero uncertainty. This is genuine expensive multi-lane compatibility overhead, not a protocol failure.

Two low-complexity product improvements on WinDivert only:
* Original fixed credential generation has one exact RX filter for its actual port set (all 1/2/4 ports, physical source/destination/interface scoped). No per-lane kernel callout/overlapped allocation or scan. One-port filter byte-identical. WinDivert timed renewals already whole-generation, so no in-place filter mutation. Zero extra queue/worker or timer.
* The Game owner already yields ready encrypted records. WinDivert uses one shared TX handle; flatten the same previous lane-major order into <=16-packet packed IP batches across lane boundaries, preserving each lane FIFO/SEQ/PN. M1/M4/outer receipt settlement uses the existing mixed-row batch function under one group and one outer lock. No waiting for new records, no FEC/math/ACK/QoS/retx change, no fabricated prefix. Unknown SendEx remains fatal. WinXDP retains its original per-lane native flow.

Validate on exact new Win no-probe source with same-host 6209→shared Gen Game4 Fixed6 DOWN, plus actual Game2 Fixed short coverage. Existing Normal single-port source path unchanged; existing same-host Normal/Fixed pairs on 6209 remain evidence. Physical AX200 still NOT_RUN. No central/default promotion before decision.

```feature-impact
{"kind":"updated","ids":["windows-native-transport"],"reason":"Simplify multi-lane WinDivert to single exact receive filter and shared ready-only transmit batch; selected normal WinXDP path untouched; actual comparative evidence pending."}
```
