# H3258 bounded Android Fixed6 cold SO_SNDBUF A/B — REJECTED

Exact diagnostic-only experiment `d406241528144c653fd4d91b1c2e28ca41f44643` on original1769+H3256 observer, no H3257 Off modification. Original owner Android Normal RAW Fixed6 only, unique cold Arc at start or legitimate route-scope reopen, explicit observer and request262144, no sysctl, no SO_SNDBUFFORCE, no live mutation, no replay or path authority alteration. Native build [51890597114](https://github.com/lly8666/wbd-next/actions/runs/51890597114) PASS. First actual job [51890681407](https://github.com/lly8666/wbd-next/actions/runs/51890681407) failed AVD adb root closure before business; immutable same-product fixture-only one retry [51891133553](https://github.com/lly8666/wbd-next/actions/runs/51891133553) job160432593335 SUCCESS, raw ZIP17889363050, both true ordinary app 2TCP exact SHA/EOF, shared-TUN owned Stop, stock API36 emulator. No WAN shaping/wire cap or FEC downgrade.

| metric | Original control | Raised (262144 requested) |
|---|---:|---:|
| Cold effective SO_SNDBUF bytes |229376|524288|
| Initial outq/POLLOUT |0 / true|0 / true|
| Actual first EAGAIN readback |outq230656, effective229376, POLLOUT=false, no POLLERR|none|
| actual kernel EAGAIN batches / untouched |3103 / 67180|0 / 0|
| actual kernel partial batches / untouched |4739 /64248|6 /60|
| total actual batch untouched |131428|60|
| source accepted / M4 noncopy |195368 /49512|222114 /21|
| parity planned/generated/copied |245659 /245306 /163242|279109 /278629 /278442|
| parity M4 noncopy |81916|39|
| TCP M4 nonproof |49351|21|
| Client queue peak/1056 |198|186|
| CPU raw ticks server/client |973/1480|1283/1710|
| TCP receiver formal 20s Mbps |82.679|104.941|
| Actual UDP sent / origin received / app echo received |1000/980/979|1000/1000/793|
| UDP echo P99 ms |19.163|162.715|
| Actual gateway ICMP replies/20 |20|16|
| Ping P50/P95/P99 ms |5.34/23.3/27.7|14.9/93.5/93.5|

Both terminal Fixed6 requested1/applied1/profile6/pending=false, no source mailbox refusals or eviction, server and client cleanup. Raised socket almost eliminated kernel noncopy but relay echo return loss 21/1000→207/1000, gateway ping loses4/20 and p99 >3x. TCP throughput +26.9% and CPU +22%, but **quality regresses drastically**; this is not a solution for user priority. It proves local socket backpressure real (first EAGAIN full nonwritable queue); simply enlarging buffers transfers pressure to later phases; FEC same-grade more of planned parity succeeds at driver without preserving low-latency delivery. Reject default and do not include this source in H3261. Preserve original socket size. Future investigation may use actual local sender pressure to bound new bulk data admission and preserve established ACK/control/repair; no current evidence of suitable mechanism. Device/cellular physically untested. No further buffer test.
