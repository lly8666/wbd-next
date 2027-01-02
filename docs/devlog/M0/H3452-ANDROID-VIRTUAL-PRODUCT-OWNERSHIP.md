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
