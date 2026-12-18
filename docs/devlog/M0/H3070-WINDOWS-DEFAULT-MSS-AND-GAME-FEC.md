# H3070 Windows local MSS default and Game FEC early-service review

Enable app-side MSS alignment by default for native Windows Normal and Game owners. Only app-side SYN without timestamps needs alignment. Timestamp-capable local peers, Middle TCP parameters, Linux and outer headers and handshake are unchanged. Retain the explicit control only in probe builds. H3069 did not establish a consistent Windows GET regression; no claim of all-case throughput gain.

Game WinXDP already polls eligible inner FEC parity every bounded TX source turn, subject to actual kernel credit. GameFecTx takes closed parity immediately, independently of staggered copies; partial source groups still wait for the existing close time. No redundant Normal wait rule or change to Game lane scheduling, FEC wire format or outer repair. Validate current behavior with the existing deterministic Game4 FEC test and real Fixed6 Game2/Game4 400ms GE20 Windows uplink to Linux L4 (controlled same-host), plus Normal browser upload. Verify aligned=true from each Windows owner, actual Game FEC repair copy and owned Stop. Hardware/public paths out of scope.

Status: candidate, real CI evidence pending.
```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Enable Windows local plain-SYN MSS alignment in the shared Normal and Game native owner by default on this experiment; Game retains its existing immediate closed inner FEC repair scheduling."}
```

The first governance job 50306075592 reported missing feature impact declaration, not a runtime verdict. The exact business run is independent. Fixture-only browser commit ea3ec716a restores the existing exact candidate selector and the adaptive workload (no product setting override).
