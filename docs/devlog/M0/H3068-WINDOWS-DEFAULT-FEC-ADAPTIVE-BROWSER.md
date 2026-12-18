# H3068 qualify default sparse Windows FEC on adaptive browser load

H3066 Windows AB changed only the sparse idle scheduling switch and kept the exact same product bytes. At GE20/400ms/Fixed6, 30s browser upload rose from 6.27/7.31 to 15.01/15.37 Mbit/s, verified driver-copy/plan reached 99.90% from 88.51%, and >1s origin read gaps changed from 18/199 to 0/449. It is a product repair targeting unused, already-planned parity rows, not additional redundancy. H3066 reversed pair remains independent evidence. H3067 found that aligning the local advertised payload removes very small data records on this path; the incremental benefit after the main FEC correction is unknown. Previous H3065 generic recovery change is not included.

This validation checkout enables the bounded source-drained FEC opportunity by default for WinXDP Normal Fixed/Auto pipeline, not dependent on probe tooling or a user config override. If no closed job is ready or native transmit is full, unchanged owner/expiry behavior applies. On probe builds only, explicit test policy 0 retains the old behavior for controlled causal work. No change to FEC codec, profiles, wire formats, Linux default, inner TCP recovery or build/OS security. Not a release.

Exact Windows same binary both arms with default FEC and no override; only local SYN MSS treatment switches. True private browser bidirectional fixed request workload plus four real POST workers whose closed block sizes adapt 256KiB/1MiB/4MiB, bar receipt integrity, body stalls, resource and one additional clean Normal Off/Auto functional pass. Separate synthetic JS preflight checks unique job IDs and size transitions. This adaptive fixture retains private HTTP, not public Ookla, not streaming HTTP/2 or a broadband capacity test.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp","fec-fixed"],"reason":"Validate default Windows source-drained FEC and isolated incremental local MSS alignment with private adaptive browser measurements and unaffected mode smoke."}
```
