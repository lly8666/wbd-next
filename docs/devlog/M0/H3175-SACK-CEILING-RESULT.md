# H3175 SACK timer ceiling result: less timer ACK, not more throughput

Exact source 1496e82a514c0d57e0e7c52a5cbcd652222d5757, native build 51743965045. Four same-runner Actions 51744842147/51744842120/51744859494/51744859507; 24/24 exact TCP bytes/hash/EOF, real 2Mbps UDP offers, zero receiver socket drops. Both endpoints verified 1000us/2000us existing Middle compression cap. Other H3174/H3172 modes off. Original artifact SHA256/CRC audited. GE20 Fixed6, 2×80/8×20/8 unrestricted.

Median same-runner 2ms vs1ms:
- 2-flow160 timer ACK −92.80%, pure ACK −0.995%, TCP +0.45%, UDP essentially unchanged, CPU/GiB +0.86%; all eight zero local admission refusal.
- 8-flow160 timer ACK −55.12%, pure ACK −8.31%, actual TCP admission refused −5.48%, TCP +0.224%, UDP −0.034 point, CPU/GiB −1.15%; new SACK block preflush +38.56%, all retrans bytes +9.69%. Slow EPYC7763 UDP drops 23.77→12.90%, pure ACK actually rises 9.72%, other three UDP mixed.
- 8-flow unrestricted timer ACK −70.90%, pure ACK −5.16%, actual TCP refusal −2.91%, **TCP all four lower** median −2.93% (range −3.48 to −0.24%), UDP −0.067 point, CPU/GiB +0.058%; SACK new-block preflush +12.06%.
All 16 eight-flow peak admission1016. Genuine per-flow ACK timer mechanism confirmed but some timer savings shift to SACK preservation flush and sender feedback/recovery. No selection or default change; retain original 1ms. No ACK filtering or wire change. Detailed per-run evidence attached JSON.
