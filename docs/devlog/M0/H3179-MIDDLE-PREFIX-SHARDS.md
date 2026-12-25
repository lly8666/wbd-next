# H3179 bounded prefix and full Middle stable partition trial

H3176 has genuine two-flow partition capacity but only batches established pure ACKs, and repeatedly reacquires the shared work mailbox lock for every selected candidate. This particularly leaves client upload DATA and controls serialized. Two independent opt-in arms on H3176 server:

1. WBD_H3179_MAILBOX_BATCH=1: existing H3176 pure-ACK cap/selection unchanged; one shared lock for at most the original 2/4/8 ready head prefix, each original WorkTurn charge and dynamic admission remain authoritative, no skip/reorder of nonmatching head, output order same. Pressure snapshot uses relaxed atomic hint populated under original lock, not admission authority. Actual prefix calls/items reported.
2. WBD_H3179_ALL_MIDDLE=1: same bounded prefix but select all already-authenticated Middle heads (not UDP/local, no increased capacity). Compute real lane after dropping shared lock, known tuple to existing owner, unknown tuple gets small batch-local assignment to smaller current partition so same tuple never concurrently appears on both. Full Packet::parse_reuse/checksum, private-peer and Socket/TCP state machine remain on actual unique owner; same-flow FIFO and original cross-lane input-index output order preserved before true M4 receipt. No output generated until sync join; this is not asynchronous M4/state pipeline. Actual all inputs/non-ACK markers reported. Tests real two independent upload DATA segments reaching actual correct origin sockets and original native DATA receipt settlement.

Both arms retain H3176 ready/credit (original shared1024, global32 input and current output soft headroom), flags default off. Measure separately under down8 and actual upload8, GE20 and healthy high PPS with exact same build previous H3176 comparator. Detect activation, full CPU, UDP and precise hashes/EOF, preserve timing and no hidden saturated runner comparisons. No default promotion.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Expand stable independent state work to bounded full Middle prefixes and isolate mailbox lock optimization, without increasing admission or changing validation and M4 receipt order."}
```
