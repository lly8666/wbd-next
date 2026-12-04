# Linux client QoS: Admission V3 test alignment

Initial SOURCE `4475b09604dfc57fb5009ccb1c9c5fc107b62ed9`: both native architecture jobs reached the Go H2202 tests and failed two old V2 assertions (fixed-length tail offset and old future version=3). Governance maintenance also failed its V2 source assertion. Rust compile had already run; no application or QoS qualification. [Native run](https://github.com/lly8666/wbd-next/actions/runs/46430372892), [maintenance run](https://github.com/lly8666/wbd-next/actions/runs/46430372862).

Update the old control tests to use the encoded TLV length and independent slice copies, still reject V1/V2 and unknown V4; real TLS tests now assert both snapshots receive the requested non-default QoS and equal KDF keys. Update source assertion to V3 and QoS propagation, manifest hash and branch workflow trigger. No hot-path changes or test threshold reductions.

Parent moved to 4295625 (Windows/WSL fixture/docs only in the checked diff); keep independent H2644 baseline until QoS acceptance. Candidate unverified; rerun only the new source.

```feature-impact
{"kind":"updated","ids":["linux-client-qos"],"reason":"Preserve initial failure and verify the new TLS-protected settings grammar."}
```
