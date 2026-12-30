# H3351 — selected Linux quality defaults

2026-12-30 UTC. Select the independently qualified H3347–H3349 work; see [48-arm candidate report](H3347-H3349-QUALITY-RESULT.md), [fairness report](H3348-GAME-PER-FLOW-FAIRNESS-RESULT.md), and [H3350 separate dynamic recovery audit](H3350-DYNAMIC-LOSS-RECOVERY-RESULT.md). Exact selected source tested 1265f70dcb7313dd82687d30c605d8b3af299e97. [Selected build 52737248962](https://github.com/lly8666/wbd-next/actions/runs/52737248962) 53 targeted tests passed and native production/no-probe ARM64 artifact 18235172740, SHA256 manifest validated. [Actual unset-selector smoke 52738135870](https://github.com/lly8666/wbd-next/actions/runs/52738135870): 6/6 business arms and 6/6 strict, feature selectors absent in both child native process /proc environs. Audit only enabled explicitly for measured receipts.

- Linux Normal Fixed4-6 P2 and Game Fixed4-6 P2 short repair default enabled, Normal Auto and grades0–3 unchanged. Explicit0 rollback maintained. Neither Windows nor Android defaults changed.
- Linux Game server origin epoll RR default enabled across Game modes; low-water service stays OFF. No BBR/cwnd/transport protocol changes. Explicit0 rollback.
- Linux Game4 140ms mode2 logical/lane capacity8192 default, payload slab capacity16MiB (previous8MiB). Mode1 and non-Linux defaults unchanged; near-full pressure stays OFF. Copy offsets and5ms deadline unchanged. Explicit0 rollback.

Actual selected sparse smoke GE20/400ms, 50pps 120s, outer replay OFF:
| Mode | Feature enabled client/server | actual echo/6000 | missing or >450ms | extra plan client/server |
|---|---|---:|---:|---|
|Normal F3|0/0|4689|1311|0/0|
|Normal F4|1/1|5945|57|26100/25948 (all copied)|
|Game2 F5|1/1|5991|12|19569/19554 (19566/19554 logical actual)|
|Game4 F4|1/1|6000|1|13046/13046 (physical52181/52172 of 52184 each)|

Both selected mixed smoke arms GE0, outer replay ON, 60s:
- Game2 F6 8 DOWN 177.71 Mbps total, 22.18–22.24 Mbps per flow, Jain .99999926, all8 flows active every second, max gap32.5ms, short8/8 P99 56.5ms, all voice zero loss. Linux server RR true low false, 27819 services; default short repair measured enabled both, server100410 copies from100436 planned, client7053/7057.
- Game4 F6 single UP 182.51 Mbps, every second active max gap18.2ms, short8/8 P99 12.51ms, voice max .05% loss, RTT P99 2.23ms, cache8192 pressure0 both; client peak7991/server1593, capacity evictions0. Actual client lane4 original base repair1348954/1349659 (99.948%), source1070404/1070909 (99.953%), extra3996/28281 logical planned; optional queued copies discarded under saturation without replacing original planned repair. Client deadline expired [0,1000,1058,1143]. No pressure or expiry policy promoted.

Raw receipts and artifacts included alongside this note. Exact source contents copied into the shared experiment branch without bringing fixture workflows or replacing its development history. Not merged into main, not an Android/Windows default promotion. No further tests or BBR tuning. Existing H3350 six Linux dynamic runs failed to reproduce persistent low throughput; hypotheses remain unproven.

```feature-impact
{
  "kind": "none",
  "ids": [],
  "reason": "H3351 corrects scheduling/capacity and short-group protection defaults inside existing Linux Normal/Game Fixed modes; no new user-visible feature, protocol, configuration schema, or advertised cross-platform coverage. Scope and performance/quality evidence remain in this devlog."
}
```
