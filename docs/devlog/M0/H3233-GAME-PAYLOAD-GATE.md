# H3233 experimental Linux Game client relay gate
Default unchanged, separate WBD_H3233_GAME_UPLINK_WIRE_MBIT opt-in; only Linux authenticated Game2/4 Off or Fixed6 depth2, original shared logical ledger, payload credit only. Configured lane count times conservative source envelope, actual accepted/uncertain L3 wire debt still limits new relay. No claim of exact future copy liability or hard line-rate limit. All existing Game FEC/repair/copy deadlines unchanged. Frozen x64 same-host crossed pairs pending.
```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Separate opt-in Game payload relay forecast on original actual-copy ledger, no default change."}
```

## Actual results — not selected
Exact product 9820b0b90b0ec9a26677cc05d5b371976fa1d3ad; [run 51878802108](https://github.com/lly8666/wbd-next/actions/runs/51878802108) 3/3 successful (x64 build/unit + two same-host crossed GE20 pairs, 4 real legs). 50Mbps up,250Mbps down,100ms nominal RTT, four actual TCP streams and separate 2Mbps UDP; FEC Fixed6, exact bytes/SHA/EOF/Stop/UDP offer/receiver-socket-drop and ledger witnesses passed. Values OFF→manual 45M gate, true fixed 40s receiver window:

|Mode|TCP Mbps|UDP loss %|Ping recv /40|Ping p50/p99 ms|Up combined drop %|CPU seconds/GiB|
|---|---:|---:|---:|---:|---:|---:|
|Game2|18.497→4.586|6.315→0.048|37→40|129/145→101/116|62.99→20.07|125.03→238.13|
|Game4|17.255→0.729|2.984→0.00192|37→40|133/274→101/110|79.50→27.48|254.52→698.60|

Game2 accepted app rate 24.130→9.896 Mbps, tail ~28.17→26.55 MB, wall gate-to-final 51.25→70.14s, actual full logical accepted L3 bytes 879109234→391010763, uncertainty zero. Artifact17885720243. Game4 accepted app rate 22.924→6.029 Mbps, tail ~28.35→26.50 MB, wall gate-to-final 53.72→105.13s, actual full logical accepted L3 1668780273→588400847, uncertainty zero. Artifact17885162842. Total L3 includes phases/tail, not fixed-window wire rate. Game4 ON actual window throughput is only 0.729M despite significant TCP source buffering; UDP + copy/repair overhead remains outside payload gate. This is not an exact copy liability controller. Do not merge or default. Need actual due copy/repair liabilities and shared service scheduling; retain original Game modes. No new matrix or product source changes.
