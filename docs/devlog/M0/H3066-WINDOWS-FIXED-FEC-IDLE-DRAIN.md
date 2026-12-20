# H3066 Windows sparse Fixed FEC idle opportunity

User-provided review correctly points to a current Windows asymmetry: the native owner sends real FEC repair quota beside fresh source records. Once source slows, its standalone repair helper polls closed jobs in deadline-only mode; an unexpired 10ms job is not eligible until its final ~1ms. Linux-style idle send behavior is not assumed on Windows. Lower copied repair/source in sparse work was seen on frozen H3063 and independent H3064; stop totals include multiple workloads and are not proof of which symbol prevented a business stall. Ordinary credit and pressure can also reduce parity.

One same-source controlled switch (available only with the probe WinXDP build): keep maximal source priority under a saturated turn, but after the existing bounded source turn is drained, use ready closed jobs without waiting until just before expiry. Change no FEC profile, number of planned repairs, bounded quantum, credit threshold, carrier wire behavior or protocol. No open group is closed early, no dummy work, timer polling or new thread. Base TCP recovery restored exactly to 0553189d for this isolation; original H3065 exact build continues separately.

Windows AB and BA are the **same candidate bytes** with only this policy switched. Linux SHA/frozen source checks remain; both directions and exact resource/hashes/Stop are required. Stop-only metrics distinguish planned, generated, copied, expired pending jobs, expired remaining rows, owner pressure, and live rows at stop; do not treat driver-copy as receiver arrival. Verify actual arm policy via explicit worker record. Deterministic unit checks open job not touched, legacy mode not ready and idle mode immediately stages closed rows, including clean proof and release.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Test sparse Windows FEC repair dispatch in true browser traffic while isolating base TCP recovery, preserving protocol and recording driver-confirmed accounting."}
```
