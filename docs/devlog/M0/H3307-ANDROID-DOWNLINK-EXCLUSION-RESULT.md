# H3307 Android downlink exclusion — representative real business

## Exact evidence

- Selected candidate source `6937f0cdcaa8727b5673cfe0061c1b6019c81061`.
- [Android x64/ARM64 exact production native build 52214136517](https://github.com/lly8666/wbd-next/actions/runs/52214136517): both ABI jobs succeeded; production/no-probe manifest and SHA checks, x64 host targeted H3307/H3285 unit checks.
- [Linux exact x64 peer 52214061083](https://github.com/lly8666/wbd-next/actions/runs/52214061083), same candidate, no-probe artifact.
- [Real Android API36 x64 AVD business run 52215607521](https://github.com/lly8666/wbd-next/actions/runs/52215607521), original artifact [18018850620](https://github.com/lly8666/wbd-next/actions/runs/52215607521/artifacts/18018850620), stored archive SHA256 `36f0703ba9fbea622f07c58a24190ece27394bb5bcebeb6bb8aefd04aeb4da31`.
- [Immutable artifact-only replay 52216450225](https://github.com/lly8666/wbd-next/actions/runs/52216450225) SUCCESS, no emulator launch, network or product execution. Its original receipt preserves the live fixture's separate final cleanup failure. Initial live attempt 52215327270 failed pre-product due to fixture overlay syntax, not business and not counted.

Two independent authenticated sessions on the same stock AVD runner: Normal Fixed6 and Game2 Fixed6, 60 seconds unrestricted receiver-window DOWN each, outer-only GE20/400ms, voice/other UDP and gateway ping. No Android performance A/B requested. The intended scope is to prove Android doesn't activate server downlink delayed-pair sending, not to estimate a speed improvement.

| Mode | Actual delivered TCP Mbps | Exact total app/origin bytes | Voice lost /6000 | Bulk lost /12000 | ICMP replies /60, P99 ms | Native owners |
|---|---:|---:|---:|---:|---:|---|
| Normal Fixed6 DOWN |72.3414756|568033280|115|208|60,426|Android/Linux gen1 joined; owned TUN removed|
| Game2 Fixed6 DOWN |48.6600789333|389726208|124|261|56,416|Android/Linux gen3 joined; owned TUN removed|

Both TCP transfers passed exact byte count, SHA and EOF checks; formal window bytes 542561067 / 364950592 respectively. Both endpoints' actual process environment selected keys were empty, including `WBD_H3299_DELAYED_MIDDLE_RETRANS` and `WBD_H3307_DOWNLINK_PAIR`. No accidental opt-out override or explicit sender opt-in.

Original server logs:

```
H3307_PAIR_DOWN_PENDING carrier=normal generation=1 role=server
H3307_PAIR_DOWN_FINAL carrier=normal generation=1 role=server accepted=0 enabled=0
H3307_PAIR_DOWN_PENDING carrier=game2 generation=3 role=server
H3307_PAIR_DOWN_FINAL carrier=game2 generation=3 role=server accepted=0 enabled=0
```

Neither session had `H3307_PAIR_DOWN_ACCEPT` or any `H3299_DELAYED_RETRANS_START/STOP` from either endpoint. The disabled default has no sender copy counter; do not claim a numerically logged zero-copy metric. The actual owner scope remained disabled, consistent with the Android request selection being false. No evidence of an unintended Android downlink sender activation.

The actual workflow was red **only at final fixture `adb unroot` transport closure** (`adb: unable to connect for unroot: closed`), after both business legs had returned their valid native Stop/owned TUN receipts. The outer fixture's full cleanup is not qualified; the original status remains red. The offline validator independently confirmed the two completed business receipts, process selector absence, actual server pending/final disabled witness, and owned native cleanup without re-executing business. No claim of physical phone/Android ARM actual performance or all possible modes. Old-version interop was not executed per the user's later instruction not to consider old-version compatibility. No additional Android actual tests launched after the two valid legs.
