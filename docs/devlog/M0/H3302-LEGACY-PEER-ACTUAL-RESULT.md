# H3302 final new Linux client to legacy Linux server actual interoperability

Actual [52089859100](https://github.com/lly8666/wbd-next/actions/runs/52089859100) SUCCESS, artifact17968276575 SHA256 9e1058bb84299f31e51fa990075e476e69132cb9af794c3783fe6932e01ccf0b. Client final source6e1903b56f54b501f3bf1eff98864f7293191fd0 / native52088929164, gate1. Server genuine pre-H3302 source6f8ce85594d3a2f21722153f7b51f62e95e94ef5 / native52079567206, gate0. Separate release manifests/SHA256 and server LD_LIBRARY_PATH, actual process flags validated. Stock authenticated Normal Fixed6, RTT400ms GE20 no rate cap, 120s four UP-only TCP flows. Real two independent client physical CPUs [0,2], server[1], apps[3].

**Actual compatibility exercised, not merely cold handshake.** New client marked537 original retransmissions, 537 copied originals, 537 scheduled/dispatched/actual extra M4 copy receipts, copied extra 738375 inner bytes, min/max dispatch 20.005/24.248ms, no cap_blocked/not_copied/cleared/pending and all three conservation flags true. Old server has no H3302 decoder/admission table; its original TCP processes the unmodified-length legacy-valid marked record. New sender logical DSACK679, one RTO and 537 logical retries; old peer ordinary behavior preserved, not a claim it gains new dedup. Actual test confirms ability to exchange marked data and delayed backups across version pair; not universal historical peer or reverse direction coverage.

Formal RX334.2159Mbps, actual offered TX336.6016Mbps, 4/4 bulk exact SHA/EOF and no zero receive seconds, max gaps ≤840.8ms. Eight short flows all exact and ≤2s (P99 861.259ms/max869.145ms). UDP each6000 offers, four small/large UP/DOWN loss counts 84/15/2/103; direct106/600. CPU client132.39s/1.1125 cores/28.27s/GiB; server90.82s/0.7632 cores/19.39s/GiB. Actual both client cores active as placement samples and mean >1 core confirms concurrency. Stop client/server0, TUN removed and namespace cleanup all. No extra trial.

|Flow|TX Mbit/s|formal RX Mbit/s|max gap ms|exact bytes/hash/EOF|
|---|---:|---:|---:|---|
|0|89.033|88.277|840.797|true|
|1|81.064|80.876|831.194|true|
|2|87.193|86.562|815.540|true|
|3|79.312|78.501|818.435|true|
