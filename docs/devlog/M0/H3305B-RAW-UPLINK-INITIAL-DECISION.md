# H3305B initial decision — real Android RAW cold capacity is the promising lever

Exact a1cfe0825966eac07308808fa15601035a2e37f4, Linux peer [52129083131](https://github.com/lly8666/wbd-next/actions/runs/52129083131), Android exact [52129083170](https://github.com/lly8666/wbd-next/actions/runs/52129083170), actual two independent same-AVD single UP [52130065536](https://github.com/lly8666/wbd-next/actions/runs/52130065536), two jobs success, final governance success. See [raw artifact verified evidence](H3305B-ANDROID-UPLINK-ACTUAL-RESULT.md).

B actual relay gate vs A1: throughput6.307→4.976M (−21.10%), logical retrans4.1692→16.1533%, RTO8→11, DSACK624→4321. Both 3 real H3285 high actual RAW stall/reopens; candidate limited36365/zero23440, grant191831325/accepted8314859 and carry1751. Noncopy3903→2965 but queue peak both1056 and tail still slow (voice P99 5525→3623ms, >1s607→823; ping P99 4488→2550ms). No selection.

C actual cold configure vs A1: reverse order same host, native kernel effective229376→524288B (request 1MiB; true clamp, not claimed 1MiB allocation), baseline one true stall/reopen, candidate zero. TCP7.410→13.027M (+75.8%), logical1.91797→.57607%, RTO2→1. Actual engine copies 135831/139791→237817/237817, partial590→0/zero-EAGAIN513→0. Source not_sent1362→0, ingress peak1056→114, UDP refusal3936→0/eviction253→0, voice losses1369→109/6000, P99 17406.6→437.9ms, >1s619→0; bulk UDP missing3279→256/12000, ping P99 2698→425ms. Android native CPU raw ticks784→1072 (+36.7%) vs higher delivered throughput; unit CPU −22.2%. No claim absolute CPU decreased. Crucially A1 limiter had no restricted/zero/blocked/wait turns in C, genuinely all copy; improvement corresponds to actual cold capacity, not new logic being activated.

**Decision:** do not promote A1 or B controller. C is high-value simple experiment on Android real RAW; qualify C alone from current central product with A1/B absent, both Normal directions and representative Game, then decide narrowly. No change to TCP/FEC/RTO, Linux default L4 or Windows. No physical phone assumption.

```feature-impact
{"kind":"updated","ids":["raw-socket-send-opportunity"],"reason":"Record two actual independent experiments; reject B, retain C-only follow-up pending direct product qualification."}
```
