# H2814 — both-endpoint Linux COPY feasibility (fixture only)

H2813 run 47842200552 SOURCE dbac3587406dab85eb9d555ed943fcdc9203998a, original joint ZIP 16070157955 SHA256 a4315de457bb00730d0c8a273e4e4e03c5eb1ea1b56b7bdffa13b3bd71a51c4c, independently checked SHA256/CRC, summary and per-case/peer JSON equality, crossed TCP byte/hash/EOF, both Stops and exact directional UDP accounting. Case order credit off/on/on/off.

| case | Mbps | combined CPU s/GiB | UDP RTT p99 ms | downstream UDP missing | XSK full | FEC source deficit | FEC parity not copied |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| off | 469.87 | 32.93 | 4.57 | 0 | 583 | 4234 | 4960 |
| on | 457.05 | 33.08 | 8.64 | 0 | 0 | 0 | 0 |
| on | 431.87 | 35.11 | 7.89 | 0 | 0 | 0 | 0 |
| off | 468.17 | 32.81 | 4.44 | 1 | 515 | 3877 | 4459 |

Credit eliminated short submissions and source/parity deficits. No net clean-case win: throughput −5.24%, combined TCP+UDP CPU/GiB +3.71%, UDP p99 near doubled, missing 1→0 is too little evidence of business benefit. Credit waits only at outstanding CQ (2196/11773), not TX-ring wait. Do not repeat/tune here; L7 remains off for the native candidate.

For each native Linux ISA and primary direction, same-host x86 B/C/C/B and ARM C/B/B/C, Fixed Maximum profile 6/P2, 400 ms RTT with zero injected loss, uncapped single TCP plus established low-rate UDP probe. B RAW/RAW; C L4 COPY/L4 COPY with 256 slots, both endpoint roles on the same H2813 bundle in all arms, EDT off, no L3/L6/L7. Use existing router-side qdisc and actual role routes/MAC; require both role TX published=completed/pending=0/owned Stop in C. Collect actual business/CPU/tail. Bilateral clean feasibility only, not high-offer final coverage, weak GE, Game or physical. No product, wire, default, main or deployment changes.

```feature-impact
{"kind":"none","ids":[],"reason":"Test both endpoints using frozen H2813 binaries; no product changes."}
```
