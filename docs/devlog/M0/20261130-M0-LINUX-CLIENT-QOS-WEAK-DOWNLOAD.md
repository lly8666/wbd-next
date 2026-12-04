# User-requested QoS single TCP 400ms download A/B

A=6d2bd41de08a883651c93287986257d238c29e90 (pre-QoS H2644), B=dfba5aecdbe0259ed723fb0b610dd015f9c4d231 (exact previously qualified ARM artifact 15389260405). Normal OFF, Linux ARM64 both endpoints, MTU1460, unpaced single TCP stream, 120s source and actual receiver bytes/hash/EOF. No extra UDP/TCP load or active rotation; clean admission before impairment. 0% fixed 200ms each direction; 1/3/5% stationary Gilbert-Elliott (mean bad run 4 packets) plus existing asymmetric paretonormal 15/10ms jitter, 50% correlation. Same runner per pair, AB/BA alternate across four independent runners; stochastic draws independent (historical tc lacks seed support). No physical Internet qualification or fixed loss trace identity. Record actual qdisc loss, CPU/GiB, app bytes and throughput; incomplete delivery remains incomplete, not 0 Mbps. One baseline build shared by all four jobs, reuse frozen B. No product change or duplicate full matrix. Results NOT_RUN at submission.

Existing 490078b baseline-cost run remains independent and was still running at initial check. No cancellation or overwrite.

```feature-impact
{"kind":"updated","ids":["linux-client-qos"],"reason":"User-requested scoped weak-network A/B; no product source change."}
```
