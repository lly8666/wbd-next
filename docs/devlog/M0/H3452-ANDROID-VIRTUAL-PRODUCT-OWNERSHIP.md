# H3452 integration: original mode initialization and explicit owner exit

The rootless entry now uses the same original dual Rust TCP/private-peer
environment initializer at the actual session setup boundary. Default
runManagedProduct calls it at the previous location after its unchanged Root
guard. The normal OS-managed VPN rootless path sets private-peer mode 0,
as the existing Device VPN policy excludes the Root private-peer route path;
dual Rust TCP is selected explicitly instead of inheriting fixture state.
Actual Rust start still supplies the native dual mode evidence.

RunAndroidVirtualClient returns (AndroidVirtualClientExit,error). Adopted
means its single-session gate acquired caller endpoint/platform ownership.
Closed means native worker (if created), Go provider and registry returned
real cleanup receipts; it does not claim the separate Java outer controller
Shell/TAP PFD has closed. StopIncomplete retains live session/owned resources;
the host cannot release the controller or start another session. Before adoption
the caller retains its endpoint and platform. Original shared reader close
must succeed before virtual cleanup closes the Go file or Java PFD; physical
default cleanup behavior remains unchanged. No actual product activation or
verified rootless READY is claimed by this isolated glue.

```feature-impact
{"kind":"none","ids":[],"reason":"Explicit experimental Android virtual entry ownership and original mode initialization; default product behavior is unchanged. Host activation and genuine rootless product acceptance remain separate, not claimed by this change."}
```

## First actual integration (2027-01-02 UTC)

SOURCE `888b3bb7456fbb91b3cdee1abe84ec9618c98b43`, run [53332382680](https://github.com/lly8666/wbd-next/actions/runs/53332382680), report artifact 18480102442. Both Android release native ABIs and a single same-source non-debuggable APK (artifact 18480101400) built and verified. The unchanged f331 server built. Real ordinary stock Android16 x86_64 consent and virtual carrier established. The original protected handshake authenticated lease 10.66.0.205/32 (actual inner tun0 MTU1279, peer MSS1420, record limits1310/1420). Unchanged server confirmed exact lease, client physical IPv4 10.248.79.3, original TLS and ChaCha Normal Off and original native M4 READY. Client selected paired dual Rust TCP, but stopped before native worker START; shared TUN reader joined, actual native terminal reports all FD/provider/registry drain. No client READY or business claim. Shell cleanup receipt absent (stock final readback has no testtap nor tun/active VPN, but not enough alone for owner cleanup). Launcher attempted Stop after automatic terminal without actual Stop UI; result primary client error and secondary cleanup observation must be recorded separately.

Follow-up: preserve original safe post-auth phase output incl. the virtual carrier phase, and only fixed operation/numeric native error codes; no arbitrary error strings or secrets. Compile and exercise the small typed pending/active virtual owner readiness extension for original Normal Off option calls; do not disable or skip repair/Health/M2. Preserve existing physical checks, actual TLS/auth, original options. H3453 provider retry sources are exact frozen 708213f58ec63caf0273a60858956b7b1e032c3b; retain same controller owner and binding if Shell Stop fails after actual native drain. No new owner or global reset. Ignore legitimate late observer receipt after terminal. Actual second run pending.

## Second actual integration (2027-01-02 UTC)

SOURCE `329e991c4c8526fb4db485a5f8abfd47df27d626`, Actions 53334181790, report18480284084; both new-source ABI build and single APK package verified. Original immutable f331 peer artifact reuses first-run SHA256 verified bundle. Actual ordinary consent, original authenticated lease 10.66.0.231/32, M4 NATIVE_SYSTEM_TUN 32ms, KERNEL_TUN 0, VIRTUAL_CARRIER 0, OPTIONS 0, LOOP 122ms all success; actual original paired Rust TCP owner START generation1, native READY, OS VPN tun0 handle441492361229 MTU1279. Original server same lease, original TLS + ChaCha Normal Off, genuine owner READY. Business gate rejected because the original server actual receipt includes /32 but regex expected bare address. No business sockets were started. Native actual same owner STOP generation1 + original Go native STOP_DRAINED + all actual typed FD/provider/registry closed, but host matcher used two capture groups with length check 2 instead of 3, causing false STOP_INCOMPLETE and refusing Shell Stop despite actual receipts. Real outer cleanup not yet proved. Correct these exact predicates; preserve rather than relax the real gates. Unit-test actual same-generation Stop/incorrect generation/missing-Go-drain using the same parsed log logic. No protocol or carrier dataplane changes in next round.
