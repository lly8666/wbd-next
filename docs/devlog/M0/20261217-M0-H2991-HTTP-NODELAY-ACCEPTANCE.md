# H2991 — accept exact committed-source reverse HTTP result, preserve H2990 in flight

H2989 run49854498136 all four jobs success; reverse B/A exact source 9a36230d33ca0175e7d879ac1a8a39bfee43ef0c, baseline H2963. Old→new HTTP3.162→9.443Mbps, median request344→109ms, origin first-last100.506→1.946ms, last-read gap99.333→0.051ms, >=80ms34→1, continuous87.724→126.144Mbps, both mode/Stop and exact hashes PASS. H2988 opposite order reproduced. Accept scoped HTTP repair on branch; no physical Speedtest or weak saturation/CPU claim. Actual job logs reviewed, ZIP not independently extracted. H2990 user-requested three grade sweep jobs run49856456868 frozen H2989 artifacts, no duplicate dispatch. H2989 cursor-only governance failure retained: evidence JSON used source instead of source_sha; historical H2988 receipt moved to context; no checker changes. No outer protocol or production changes in this batch.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Record exact-source reverse HTTP qualification and retain selected Middle-only NODELAY; no main or physical claim."}
```
