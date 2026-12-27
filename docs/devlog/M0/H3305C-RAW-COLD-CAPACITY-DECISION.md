# H3305C — direct central C-only decision

Exact product `f01b598d954f790d656aa63d130fc63149d0b555`, runtime compare to central c6233ce0 only three cold-scope source files (no A1 raw opportunity or B relay code). Linux exact x64 [52131478603](https://github.com/lly8666/wbd-next/actions/runs/52131478603), Android x64 [52131478604](https://github.com/lly8666/wbd-next/actions/runs/52131478604), actual [52132294161](https://github.com/lly8666/wbd-next/actions/runs/52132294161), four jobs SUCCESS, feature inventory green. [Raw artifact report](H3305C-ANDROID-RAW-COLD-CAPACITY-ACTUAL-RESULT.md). Actual kernel cold request1MiB → effective229376→524288 for every initial client RAW socket including Game2/4 lanes, all eight real TCP integrity/EOF plus owned Stop.

| Mode/direction | TCP Mbps old→C | Logical retry % old→C | Other evidence |
|---|---|---|---|
| Normal Fixed6 UP | 7.832→21.424 (+173.55%) | 18.2612→0.4244 | RTO17→1, FEC source not_sent8143→9, M4 not-proven8084→9, voice P99 446→440ms, voice misses94→79, Ping59/60 both P99 864→931ms, native CPU/GiB −48.1% client; no steady runner saturation or hard stall in either arm |
| Normal Fixed6 DOWN | 103.096→63.849 (−38.07%) | 5.582→3.377 | Client source notsent5→0, M4 noncopy0 both, no RAW recovery, Voice P99 432.70→435.15ms, losses115→103, ping60→59, unit client35.86→46.01s/GiB; capacity grew but low local pressure |
| Game2 Off UP | 25.674→13.866 (−46.0%) | 1.257→1.688 | real RAW reject1203→0/Backpressure651→0, ping54→60/60, voice/bulk near unchanged, CPU/GiB increased, no significant saturation |
| Game4 Fixed6 UP | 32.181→21.462 (−33.3%) | .32082→.03837 | real RAW reject4011→0/Backpressure2431→0, voice2→0, bulk nearly zero loss, client CPU/GiB increased; both AVD guests and host strongly saturated, initial startup contributed major variation |

UP repeats the independent H3305B/C direction; both improve real copied records and logical retx despite distinct baseline. The A0 Normal UP 48 sampled RAW faults were all positive-short/PartialErrnoUnavailable, C1 one; zero sampled explicit EAGAIN and no immediate outq/POLLOUT/confirmed hard stall in these direct UP arms. A positive short means real prefix, not proof of errno or local capacity; FEC source noncopy and volume are actual but do not give precise socket write-memory causality. Game results show actual lower RAW noncopy, yet useful throughputs adverse; lower offered load and AVD scheduling confound magnitude. DOWN adverse and little RAW pressure; do not pretend capacity increase alone caused every difference or all-mode gain.

**Decision:** no unconditional cold default for Android/Normal/Game; optional C-only is verified and useful for Normal high-loss upload. Reject old A1/B product integration. One further narrowly scoped pressure-witnessed existing live SO_SNDBUF adjustment, only Android actual Normal RAW client when original real definite short/Backpressure and actual socket memory/readiness prove local pressure, may retain benefit while leaving healthy/downlink/Game untouched. No generic sendmmsg short assumption or new transport controller. No physical handset claim.

```feature-impact
{"kind":"updated","ids":["android-raw-cold-send-buffer"],"reason":"Record actual direct C-only scoped evidence and no global cold default; justify only a narrow real local pressure-triggered follow-up."}
```
