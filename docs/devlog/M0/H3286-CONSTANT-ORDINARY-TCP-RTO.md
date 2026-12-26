# H3286 constant ordinary TCP retransmission interval

Baseline exact `20048d04bb2e8a5b856d8aa8350232722a9671c8` (selected product 00a5f565). Product freeze `f8e4cdcacae4ca5b4214966a05b0e1730fe8453f`. Three files only, common `crates/wbd-engine/src/v4_rust_tcp/pktkit/vtcp/{conn.rs,rto.rs,info.rs}`.

## Source facts and policy

The previous shared `Conn::on_rto_timeout` multiplied its RTO by 2 on every true timeout; `RtoState::backoff` clamped at 60 seconds or 120 seconds in Linux parity. Historical aggressive Middle SACK/RACK region waves and actual owner receipt-based recovery did not eliminate this fallback. Both Local and Middle construct the same Conn, independent of platform and Normal/Game, although their controllers and role adapters differ.

H3286 stops that exponential growth **only** for synchronized ordinary nonzero-window DATA/FIN timeouts. The current estimator is still based on measured SRTT/RTTVAR, existing variance floor (200ms), and original max clamps. New valid RTT samples naturally update its base, Karn still excludes ambiguous retransmission measurements, RFC4015 adaptation remains. No constant rate, static milliseconds, or per-packet clock was added.

SYN/SYN-ACK preserve original doubling and post-SYN-loss 3s behavior. Zero-window outstanding-data probes and separate persist retain original doubled intervals and response/orphan termination. Keep probe backoff separate from estimator base; authenticated/valid TCP window 0→nonzero resets probe backoff and only rearms an already existing real RTO with current base. A native pending head still waits for actual owner receipt; existing receipt-time anchoring remains. `TcpInfo.backoff` now reports actual applied doubling steps, separate `consecutive_timeouts` retains original retry counter. No changes to SACK/RACK/TLP, region/recovery-progress, F-RTO, congestion control, remaining retry logic, session Health, TLS, outer appearance, FEC, auth, or Game RAW.

The retry ceiling remains 8 default, Linux-parity DATA 15, SYN 6/5 parity. Therefore a truly silent flow can reach the same maximum attempts and close sooner in wall time than with exponential backoff. E.g. base300ms means 8 retries plus terminal expiry in ~2.7s or 15 plus expiry ~4.8s with no intervening progress; valid samples, owner receipt and recovery witnesses may alter actual scheduling. This is intentional, not a session Health timeout change.

## Exact targeted verification

Test-only workflow source `0e36e5e48231695ce4afd3d81623151e7ad2d7aa`: [run51954545968](https://github.com/lly8666/wbd-next/actions/runs/51954545968), job160633823245 SUCCESS. Linux x64 Rust1.85.1, no probe, production embedded/fec2 features.

4/4 new real Conn regressions:
- Active/passive sending, both parity configurations; actual clock deadline, no early or repeated same-time timeout, same base through successive DATA losses, 8/15 attempts and real Closed/deadline none.
- Real ACK of retransmitted data leaves estimate unchanged (Karn), following valid new ACK changes estimator, new RTO uses it, abort clears future deadline.
- SYN still doubles, ordinary FIN successive intervals unchanged.
- Zero-window probe doubles and valid advertised window reopen returns to base, next ordinary timeout stays there.

10 estimator tests, 9 zero-window tests (one duplicate with new group), 1 persist-give-up, 4 lost SYN and 1 native actual EDT admission test also pass. 29 test executions, 28 distinct, 0 failures. No physical network or full product performance/packaging assertion from this targeted run; combined candidate will have separate native platform qualification.
