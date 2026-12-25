# H3184 actual M4 identities, checksum/driver cost, third FEC lane

80/80 actual qualified workload legs, 640 exact TCP pairs with hash and EOF, sender UDP offer and receiver sockets qualified. Initial 8 Off legs failed preflight due to fixture incorrectly passing "fec-off" (native uses "normal"); retained, four independent corrected Actions yielded 8/8. Sources/build and artifact SHA256/CRC checked in H3184-RESULT.json.

## H3181 identity
Fixed6 16/16 (8 unrestricted, 8 actual 15s rotation tests); Off healthy normal 8/8. Actual token matched sum 12,149,016 over enabled legs; stale/unclosed 0 and no clock/order error. All 8 rotation legs completed actual generation 2 or 3; four enabled legs completed 1/2/2/1 handoffs. Not async by itself. Off all 4 slower (-1.33% to -3.88%; median -1.72%); no default.

## H3182 exact checksum, actual AF_XDP stage
32/32, four same-host paired Actions (2 x86 Xeon8573C, 2 ARM V3), cap160 and uncapped GE20. Native 1460B arithmetic exact isolated x86 ~27.4%, ARM ~24% lower time. Actual no-probe uncapped median TCP +0.87%, UDP loss -1.12pp (3/4 improved), CPU/GiB -0.93%; cap TCP -0.02%, UDP +0.04pp, CPU/GiB -0.37%. Marginal, mixed and no queue cure. Driver probe calibration uncapped TCP -0.42%, CPU/GiB +0.18%; cap -0.16%, +0.18%. Sampled driver CPU for uncapped server main: actual NEED_WAKEUP sendto kick 20.27–23.33%, median 21.92%; header/checksum median 4.00%; UMEM copy+descriptor 0.94%; route lock 0.51%; CQ 0.36%; publication 0.51%. This is actual netns AF_XDP veth workload, not physical zero-copy CPU claim. All 16 uncap queues peak1016. Prioritize actual kick reduction/common backend; do not skip required wakeups.

## H3183 independent third FEC core
24/24, four independent host types (EPYC9V74, N2, Xeon6975P-C, V3), same 3-core server mask ref3 vs fec3, separate ref2 resource control. Enabled existing tail actually returned ~20k–67k blocks per leg, 0–3 retired returns; no policy downgrade, original actual driver copied repair rows. Same3 unrestricted median TCP -5.84% (3/4 slower), CPU/GiB +3.63%, UDP -0.61pp mixed. Cap TCP -0.19%, CPU/GiB +0.72%, UDP +0.12pp; no reduction of queue peak1016. Three hosts client confined to one remaining CPU with 94–98% median busy, so their throughput is resource limited; remaining non-saturated Xeon still -10.21%. Server2 vs server3 is not compute-identical, no causal comparison claim. Pure math sampled approximate all-session original packing ~1% main CPU, quantum ~4–11%, per-row original callback (includes sealing etc, not algebra) ~15–20%. Helper CPU0.38–1.36s on unrestricted. No default/promotion.

## Next
Actual H3187 bounded existing child/M1-M4 overlap and H3186 exact settlement reuse separately built; four paired tests pending. H3188 bounded Elastic reserve only fallback, original shared TCP credit unchanged. Driver 64 ready-only single-publication feasibility under study; cannot enlarge a constant alone, preserve real M1 credit/FEC/PN/ring/Stop.
