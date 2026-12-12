# Linux native Recovery first crossover and matched GE0 jitter follow-up

Source 6861154f7828c231770a7ab7cf6648ced87e5933; Actions 48990368821, build and six native x86 jobs succeeded, 48/48 MEASURED_EXACT. The recorded results below are equal-arm means and sample maximums from the six job logs, not an independent ZIP replay.

| scene | N per arm | steady Mbps OFF/ON | endpoint CPU s/GiB OFF/ON | host CPU s/GiB OFF/ON | max steady gap s OFF/ON | gaps >=5s OFF/ON | gaps >=10s OFF/ON | zero receive seconds OFF/ON | ON armed/due/generated |
| --- | ---: | --- | --- | --- | --- | --- | --- | --- | --- |
| GE0 up fixed delay | 12 | 406.7126/406.8642 | 39.4295/39.5154 | 45.6433/45.7479 | .402825/.403281 | 0/0 | 0/0 | 0/0 | 0/0/0 |
| GE20 up | 6 | 203.2827/204.6419 | 68.0732/68.2379 | 72.4996/72.8605 | 18.747739/9.746234 | 2/1 | 1/0 | 48/27 | 99/9/8 |
| GE20 down | 6 | 208.8266/207.6041 | 61.8765/62.9979 | 66.5539/67.5932 | 9.123373/2.141252 | 1/0 | 0/0 | 35/16 | 104/14/12 |

All six download pairs reduce their own maximum gap; upload is mixed (R1 worsens, R6 improves markedly). Extra retry counters are generation/last observed, not delivery. No default promotion.

Important comparator correction: Windows GE0 used shape-ge0-long (200ms each way, 20ms jitter, 50% correlation, paretonormal, no loss). Linux first GE0 had constant delay. The next six ABBA/BAAB runners retain the exact Linux bundle from artifact 16623317465 (ZIP digest verified) and change GE0 to matching jitter only, retain zero actual drops, report normal TCP retransmission/timeout/reordering counters for both arms, not merely optional Recovery counts. This isolates jitter relative to the first Linux run but is still not identical to Windows/WSL topology or product packaging. No product changes, no physical/ARM claim.

```feature-impact
{"kind":"none","ids":[],"reason":"Experimental Linux fixture and measured result only, no product default or transport change."}
```
