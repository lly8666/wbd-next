# H3017 — exact Stop and atomic CPU receipts for original dual-stack service

H3016 source 7d48cd455 run 49967851376: eight native cases pass. The two x86_64/aarch64 clean 60-second dual-family concurrent pressures each delivered 600,047,616 B per direction, exact TCP/EOF and 6,000/6,000 UDP per endpoint. Both real assigned TX threads per runner worked on distinct CPUs and joined; single-CPU controlled fallback also passed. IPv4-only, IPv6-only, exact pins, owned firewall and NAT66 pass. Archival receipt reports both reds without changing their outcome.

Fix what the red receipts prove, not the wire. In the actual renumber exercise every old/new IP and unchanged IPv4 application result was exact, but the final process returned 1 despite balanced owner joins, empty L4, listener/rule cleanup and shared TUN release. The managed-independent mux reader and admission loop are sibling contexts; stop signal may wake the mux first, returning its exact net.ErrClosed before the loop observes its own cancellation. Suppress only that exact owned-mux cancellation after the common parent has canceled. Preserve genuine data, close, joined, filter and cleanup errors. Test the documented race plus wrong endpoint/wrong error cases. In GE20 both exact initial applications worked, but concurrent original Go logs tore the Rust TX worker START receipt and the 60s load did not start. Format the three cold Rust receipts, then write each short line once; keep strict START/WORK/STOP, actual kernel mask and CPU checks. No scheduling, FEC, TLS, TCP-like, or uplink policy change.

Add a seventh lifecycle case verifying the real foreground management launcher with private config and control socket, omitted listen and a selected NIC, both native clients concurrently authenticated, actual status endpoints and owned restoration. No systemd, external router or host network change.

Functional intent M0/M0-DUAL-RUST-TCP, experiment only, 422279122 stage dual-check request `outer-dual-check-base-<S>`. Build S once per native ISA, run four dual concurrency/pressure/CPU arms and seven isolated address/entry lifecycle cases in parallel, not rebuild per case. Candidate is NOT_RUN at freeze. No claims outside authorized isolated same-runner fixtures.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp","dns-split-ipv6","path-mtu-budget"],"reason":"H3017 — exact Stop and atomic CPU receipts for original dual-stack service"}
```
