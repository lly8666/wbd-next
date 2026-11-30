# Linux client QoS experiment

User-authorized child branch `experiment/m0-linux-client-qos` from H2644 `6d2bd41de08a883651c93287986257d238c29e90`; no edits to parent or main.

## Candidate
- Replace the old fixed admission extension with a versioned length-delimited settings TLV inside existing TLS-protected admission. No extra round trip, no change to outer TCP-like/TLS-like frames, FEC, PN or AEAD algorithms. No old-format compatibility path.
- Client selects priority low/normal/high and ready scheduler flow-fair/small-strict (inner IPv4 length <=256 bytes). Server applies the declared enum directly. Normal, fixed/auto FEC and Game use existing native owner paths; Game lanes retain common settings. Linux raw server sockets carry local SO_PRIORITY across lane/reconnect lifecycle. Both endpoints schedule eligible existing ready sources before sealing, preserving same-flow FIFO; no new global sender, timers or extra queues.
- Local multiband fq handles priority with existing EDT pacing; optional server CLI installs fq once on explicitly selected interface. No fixed per-client bandwidth guarantee, no remote bottleneck control. Already sealed/unread packets are outside ready-quantum scheduling. Windows client UI/runtime not in scope.

## Qualification
Native x86_64/aarch64 build, Go settings TLV, Rust ready ordering, original lane continuity matrix including failed candidates, two-client UDP contention with exchanged high/low ranks and local TBF/fq bottleneck. All results NOT_RUN at source creation; Actions evidence required. No performance or lifecycle pass claimed.

```feature-impact
{"kind":"updated","ids":["linux-client-qos"],"reason":"Experimental Linux client settings and native QoS scheduling."}
```
