# H3447 unified Android outer carrier owner (experimental)

This adds a mergeable product-side **control** provider under
`android/app/src/main/java/org/wbdnext/android/outer`, and AIDL under
`android/app/src/main/aidl/org/wbdnext/android/outer`. No product feature is
activated, no service is exported/added to the product manifest, and the
default Root path is unchanged.

## Host contract

Use the official normally authorized Shizuku UserService binding to
`org.wbdnext.android.outer.OuterCarrierService` from the ordinary app and
require actual Shizuku UID 2000. Grant UI is the host's responsibility.
The service verifies its shell identity, context attribution and existing
platform permissions. It never changes entitlement, hidden API policy,
SELinux, system permission grants or packet routes.

`IOuterCarrierControl.acquireOuterCarrier()` returns one
`OuterCarrierLease`: real interfaceName, kind (VIRTUAL_7 or ETHERNET_5),
sessionId, actual observed controlState and one transferred dup PFD.
Use `OuterCarrierAppOwner` with the typed Binder and call
`detachForNative()` exactly once after loading native entry. At entry,
the shared H3431 Rust VirtualLan owns that FD, including failure paths.
Do not create another TAP or copy the carrier packet implementation. The
Shell retains the original control FD and its own named system request;
it performs no DHCP, ARP, packet read/write or hot-path IPC. Go/Rust H3441
binding receives the actual FD/name; no configured link budget is invented.

For normal Stop, first run the original app native Stop, join owned workers,
and confirm the detached FD was closed. Only then call the app owner
`stopAfterNativeDrain(true)`. If not detached, the app owner closes its
transfer duplicate first. The service matches sessionId and actual Binder
caller UID; it rejects unknown ownership, never performs a global reset.
The final actual TAP disappearance checks whether all FD references were
indeed drained. On service destruction it attempts only the recorded owned
session's normal release; incomplete/unknown cleanup is reported and no
new acquisition is attempted by that unresolved service. A vanished
Shell owner cannot prove prior flag ownership: no cross-process recovery
or persistent background flag manipulation is provided.

Selection: named virtual is preferred only if actually exposed and all
normal authorization prerequisites are met. If named start fails, no
silent downgrade. Android API30–35 can attempt the H3439 qualified legacy
Ethernet path only when services, known observed baseline, exclusive
candidate/requests and no other sharing are confirmed. The H3439 control
state machine was extracted without DORA/packet IO. Android14/15 fixed
flag dump is not evidence of OFF; only the positive owned-TAP filtered
list evidence can qualify originally-ON, unchanged flag. API29 and below
have no verified managed outer product path in this provider.

Virtual Stop: system stop type7 only while this named TAP is the exclusive
observed downstream; verify no downstream before close control FD, then
TAP removal. Legacy Stop: verify own external+system request (1→2), invoke
normal type5 Stop and observe internal release (2→1) before releasing own
request (0); while flag is still ON close final control FD and wait for
the actual tracker record and kernel TAP removal. Restore OFF only if
this live owner changed a proven OFF baseline and no other resource now
exists. Originally ON is left unchanged.

## App owner compile correction

The app-owner JSON diagnostic status literals were corrected for Java
compilation (source 7a81a3c8). This has no behavior change to the product
or the original Root default; no new feature is activated.

## Test scope

The separate ordinary installable H3447 fixture uses the exact provider
source, AIDL and existing H3431 JNI/Rust VirtualLan unchanged. Fixed private
runner UDP nonce is confined to this fixture and is not in provider code.
API33 Shell CLI case validates exact same control core and FD transfer
contract without Shell packet I/O; it is not claimed as an ordinary-app
UI test. Ordinary App UI/Shizuku consent and native FD handoff are separate
actual jobs. Stock API33 TV is x86 32-bit; the existing Rust platform cfg is
x86_64/aarch64 only. The separate pure-Java control-only test APK demonstrates
ordinary-app PFD detach/close, not i686 Rust/product support. The supported
ABI native fixture also attempts official API30 Automotive x86_64.
No WBD protocol, real TLS handshake, app routing or original
product default is altered.

```feature-impact
{
  "kind": "none",
  "ids": [],
  "reason": "Experimental internal Android outer carrier control provider and isolated fixture only. No existing product or Root behavior is enabled or changed; product host integration needs its own end-to-end qualification."
}
```
