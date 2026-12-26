# H3236 narrow client local-ready candidate (not selected)
Default OFF, WBD_H3236_LOCAL_READY=1 experiment only. Shared TUN original Normal Linux path with established ungated ordinary DATA tuple and existing selected contiguous ready heads only. Limit four, original 32 input quantum, lower 16 generated-output room; no queue/worker increase or waiting. Only defer deadline reconciliation until end of actual prefix. Each Local Conn.receive, drive, ACK/window/OOO, native output publish and admission receipt remain unchanged, because collapsing drive itself changes advertised credit and per-turn output behavior. Any unmatched head remains queued. Invalid original TCP parser remains authoritative, and private-pass-through shape excluded. No current performance claim; unit and x64 native build pending. No capped link or additional mode matrix.
```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Opt-in sameflow local ready prefix deadline-reconcile experiment, no default behavior change."}
```

Separate H3236 WBD_H3236_PUBLISH_READY=1 leaves refresh on original path unless explicitly requested. Only aggregate existing pure ACK local outputs with exact packet order and no native DATA admit timestamps; TUN ready writer uses one lock, each ACK stays one datagram, never GSO. Tunnel outputs are append-only in sequence with no token; unexpected controls/payload/room flush previously staged output, then original publish. Max4 selected inputs, no A4 split concurrent, no rate limit. Two architecture same-host Off8 UP crosses pending, baseline and candidate use exact same build. No FEC or physical copy changes.

## H3236 final measured rejection
Exact first source c6dfdcd2b00c74f4fc0ccdabc071b15a2db3bb4d, common OOO/relay/deadline gate unit + native x64 PASS run51880131183. Exact publication source 3a7785ddb9e991e747345c94409de1aee0bfa12a, [run 51880362812](https://github.com/lly8666/wbd-next/actions/runs/51880362812) 4/4 jobs (x64/ARM native builds + two same-host pairs, all four actual 40s business legs). Common unit verifies exact 3600 accepted relay bytes, local OOO, flags/credit guard and deadline reconciliation (v2 defer4/final1/net3). Embedded ACK append helper native feature unit was not explicitly invoked in standard cargo default filter; both native builds passed and real upload exact qualified. No claim of raw every-frame packet capture; writer code retains each ACK independently and append witness records real queued frames.

Unrestricted external direction both ways (`netem` 50ms each, 100ms RTT, no external rate shaper, queue cap262144 never approached), Normal Off, 8 TCP upstream and separate 2Mbps UDP, original default sparse unset, all manual rate gates unset, publication ON with refresh OFF. OFF→ON:

| Arch | actual TCP Mbps | CPU sec/GiB | client publish calls | Ping p50/p99 ms | tail bytes | main TX worker avg / samples ≥95% |
|---|---:|---:|---:|---:|---:|---:|
| x64 | 1000.513→979.696 | 14.8673→15.1440 | 3,617,505→2,672,234 | 110/113→110/113 | 50,916,000→50,405,410 | 97.76%/39→97.65%/39 |
| ARM64 | 685.441→674.011 | 23.6501→23.9351 | 2,522,670→1,965,968 | 114/124→115/121 | 48,234,131→49,087,375 | 97.26%/39→97.10%/39 |

Both all-start masks same within pair, server RX worker far from saturation (~25–31%); both UDP loss zero, ping 40/40, qdisc drops zero each direction, receiver socket drops zero, every TCP flow exact bytes/hash/EOF, original Stop, hard no-rate checks and queue pressure false. Up qdisc max queue x64 5060→5130, ARM 3680→3581; down 649→631 and528→511. Wire window throughput x64 1101.22→1077.52Mbps, ARM 755.40→742.73Mbps. All actual worker/queues in original artifacts.

| ON witness | prefixes | packets | avg prefix | max | no shape/gate | fallback | nonempty publish batches | saved calls | ACKs retained | tunnel frames retained |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| x64 | 352415 | 1285828 | 3.65 | 4 | 8586 | 1070 | 343665 | 883776 | 628133 | 1209015 |
| ARM64 | 205761 | 747488 | 3.63 | 4 | 10152 | 229 | 200482 | 517479 | 364692 | 707401 |

Measured total publication calls -26.13% and -22.07%, yet actual throughput -2.08% and -1.67%, CPU/GiB +1.86% and +1.20%. This is a clear negative result, not a lack of opportunity. Candidate remains rejected and not merged/default, no Fixed6 follow-up or larger batch. Focus next on per-segment Local state/relay/copy cost or true pipeline ownership, not publication count alone. Refresh-only not independently field-tested; do not infer its benefit. Artifacts x64 17885543586, ARM64 17885567303.
