# H3200 — actor dispatch only for real independent service and same-core contention diagnostic

H3197 actual 32/32 functional, but median eight-flow -5.19% and single-flow CPU/GiB +6.81%, no single-flow useful overlap. Two orthogonal explicitly default-off controls WBD_H3200_M4_SEAT_ONLY=1 (dispatch actor only when original single deferred service seat with actual token inventory exists; all other ordinary driver batches use original path) and WBD_H3200_M4_LOCAL_SERVICE=1 (only while actor is executing and true fenced service seat is consumed, service root/child serially on main via existing helper=None path/old budget; all original nonactor A4 service unchanged). Validate separate variants, no extra queues or capacity. Actual dispatch/wake/reply aggregate clocks reported H3200_M4; wake includes actual scheduling and dispatch submission, reply is actual wait return beyond max(driver end, wait begin), not entire wait or fabricated CPU. Existing actor single actual publication permit, same original driver report and P1/P2 proofs, no default/policy/crypto/FEC change. No throughput prediction. 

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Experimental exact original independent-ready seat and no same-core helper contention variants after H3197 negative performance; default unchanged."}
```
