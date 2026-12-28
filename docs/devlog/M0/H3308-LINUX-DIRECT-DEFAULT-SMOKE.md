# H3308 Linux direct-all-mode defaults scope smoke (representative only)

Exact immutable source `485a7ee3f6d3c3f3b6e5fb13a97a1f7b134f486b`; native x64/ARM64 [52224407970](https://github.com/lly8666/wbd-next/actions/runs/52224407970) both SUCCESS, production no-probe manifest and SHA256 validated. Actual native scope run [52226166531](https://github.com/lly8666/wbd-next/actions/runs/52226166531) both jobs SUCCESS. Original H3307 detailed performance matrix had 14 jobs/28 same-host pairs/56 arms; H3308 user-requested direct Linux server/client default supersedes preference negotiation only. Do not repeat or conflate H3307 A/B with this four-arm smoke.

Two representative paths: Linux x64 Normal Off GE5 and ARM64 Game4 Fixed6 GE20, 400ms RTT; UP and DOWN separate fresh sessions, four same-direction TCP bulk streams 60s unlimited, accompanying 4 sparse small/large UDP streams, ping and 8 short TCP requests. Both Linux native process environments genuinely unset WBD_H3299_DELAYED_MIDDLE_RETRANS, both direct H3299 START enabled=1 before formal bulk, no H3307_PAIR_DOWN_PENDING/ACCEPT/FINAL or preference marker on either endpoint. Actual bulk sender positive retry/marked/copied/extra and receiver positive decoded/suppressed; no fake witness. Full typed sender/receiver receipts plus original business/queue/CPU/provenance gates retained. 4/4 arms 16/16 bulk and 32/32 short exact hash/EOF; both endpoint Stops and all namespace cleanup successful. No false-admission invalid/capacity fail-open/recommit.

|Path direction|Formal Mbps|Logical bulk retries|Copied retries|Actual extra|Main RX decoded/admitted/suppressed/rejected|Unit CPU client/server s/GiB|UDP pressure misses four streams|Ping replies/sent P99ms|CPU ≥95 samples by core|
|---|---:|---:|---:|---:|---|---|---|---|---|
|ARM64 Game4 Fixed6 down|78.46|23|24|24|48/24/24/0|85.23/100.20|0/1/0/0|170/170 409|0/52/0/0|
|ARM64 Game4 Fixed6 up|91.77|991|989|989|1980/991/989/0|102.09/77.31|0/3/0/3|170/170 419|45/0/9/0|
|x64 Normal Off down|373.49|122927|122925|122059|233483/122056/110037/1390|8.13/15.35|91/129/85/132|167/180 827|0/0/13/0|
|x64 Normal Off up|301.87|92005|92000|91933|175751/91815/83936/0|19.84/8.49|136/79/131/84|169/180 408|22/0/0/0|

This is direct-default runtime scope and real-copy witness on two representative modes, not a new same-host performance comparison or blanket all-mode independent quality proof; H3307 already measured each Linux mode and direction, with x64 Game4 throughput/CPU tradeoffs documented. No extra Linux tests started after smoke. Windows/Android actual scope reported separately.
