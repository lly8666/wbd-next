# H3070 Windows local MSS default and Game FEC early-service review

Enable app-side MSS alignment by default for native Windows Normal and Game owners. Only app-side SYN without timestamps needs alignment. Timestamp-capable local peers, Middle TCP parameters, Linux and outer headers and handshake are unchanged. Retain the explicit control only in probe builds. H3069 did not establish a consistent Windows GET regression; no claim of all-case throughput gain.

Game WinXDP already polls eligible inner FEC parity every bounded TX source turn, subject to actual kernel credit. GameFecTx takes closed parity immediately, independently of staggered copies; partial source groups still wait for the existing close time. No redundant Normal wait rule or change to Game lane scheduling, FEC wire format or outer repair. Validate current behavior with the existing deterministic Game4 FEC test and real Fixed6 Game2/Game4 400ms GE20 Windows uplink to Linux L4 (controlled same-host), plus Normal browser upload. Verify aligned=true from each Windows owner, actual Game FEC repair copy and owned Stop. Hardware/public paths out of scope.

Status: scoped actual same-host business verified; no physical or release claim.
```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Enable Windows local plain-SYN MSS alignment in the shared Normal and Game native owner by default on this experiment; Game retains its existing immediate closed inner FEC repair scheduling."}
```

The first governance job 50306075592 reported missing feature impact declaration, not a runtime verdict. The exact business run is independent. Fixture-only browser commit ea3ec716a restores the existing exact candidate selector and the adaptive workload (no product setting override).

## Evidence and boundaries

- Windows package and deterministic Game4 below-stagger early repair test: job 155172943637 in Actions 50306304627. The Windows build filtered the Linux-only MSS unit to 0; the exact frozen shared MSS unit actually passed on Linux in Actions 50307477094.
- Normal Fixed6: Actions 50306304627 job 155176085871 artifact 17232261451 proves original READY, actual browser payloads and hashes, TCP+UDP, owned Stop, and aligned=true carrier=windows-fixed with early=true. GE20/400ms adaptive four-worker browser uploads 64.37/67.07 Mbit/s; fixed 256KiB sustained four workers 16.47/15.39 Mbit/s. These are different workloads, not an A/B. Job was red only at the extra post-business assertion matching the wrong windows-normal tag.
- First Game jobs in 50306304627 reached real small TCP/UDP and aligned=true, but outdated fixture required the old L4 marker, stopping before bulk. Replay 50308009827 stopped during Windows archive extraction because unzip is absent, before product. Neither is a completed long-run result.
- Game2 and Game4 Actions 50308422125, jobs 155180123661 and 155180122997, artifacts 17230763458 and 17231918256. Frozen matching Windows/Linux exact-source packages. Actual 30s single uncapped upload under 400ms/GE20 Fixed6, steady seconds [10,25]: Game2 57.81 Mbit/s and Game4 40.32 Mbit/s, max receiver gap 0.744/0.761s. Actual authenticated Game inner parity driver copies 175417/137136; Linux L4 published=completed 276194/388206 with pending=0. Hash and EOF matched and both Stop/route cleanup succeeded. These are different runners and not an A/B or capacity claim. Both jobs were red only in an extra post-business check containing an accidental U+0008, not a missing measurement.
- Corrected both post-checks and audited the immutable artifact ZIP digests, original payload/readback and physical boundary with the archived-receipt verifier. This validation reads the production-path artifact from each real test and does not initiate any new network test. See H3070-WINDOWS-MSS-AND-GAME-BUSINESS.json.

The three representative new-source paths are verified in controlled IPv4 Windows/WSL (Normal Fixed6, Game2 Fixed6, Game4 Fixed6). H3068 Normal Off/Auto are earlier-source evidence, not claimed again. No physical devices or public speed-test endpoint; no merge or release.
