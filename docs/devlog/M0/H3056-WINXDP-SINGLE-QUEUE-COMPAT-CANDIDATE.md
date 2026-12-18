# H3056 candidate: one WinXDP business RX queue

Scope: isolated successor to H3055, does not change the kernel driver, TLS/wire, adapter selection, or offload ownership. Production Normal/Fixed/Auto/Game and pre-connect UDP DNS bind one direct XSK. Every open still checks the actual socket/program result. Read the existing queue inventory once at setup. If WinXDP reports a sole queue or the documented implicit zero queue, do not read or modify the RSS indirection table. For multiple queues perform the existing scoped steer plus readback before using queue 0, never silently miss traffic assigned to another queue. Only the historical explicit pressure laboratory may still use multiple sockets and XSKMAP. No NIC is marked compatible until actual traffic and Stop pass.

In WinXDP v1.4 program.c, ALL_QUEUES uses max(1, NumberOfReceiveQueues), while xsk.c XskReceive accepts only the socket's own receive queue. A successful zero-capabilities result is not equivalent to an API failure; failed inventory or scoped steering remains a real failure.

USB tether RSS_GET_BEFORE evidence is separate from AX200's earlier Generic TX_BIND / driver RSS INVALID_OID. No claim about a physical device, its actual queue count, or any repair to driver admission. H3055 run 50253614109 proved physical Bootstrap UDP returned to queue 3 of 16 on WSL vEthernet under XSKMAP, and Normal direct XSK opened successfully, but old fixture omitted the current Linux service's required lease flags, preventing handshake/business. Use the verified unified shared-TUN fixture contract for the next run; no change to product admission.

```feature-impact
{"kind":"updated","ids":["gui-config-feedback"],"reason":"Qualify the GUI-launched WinXDP carrier on direct single-queue and scoped steering paths without altering ownership or the wire."}
```
