# H3453 live owned Android outer Stop retry (experimental)

H3447 discarded its live carrier reference and marked the app handle stopped
even after a real incomplete cleanup. Retain the same UID/sessionId and
actual remaining lifecycle stages. Recover only the existing owned session.
New acquisition remains blocked until that existing session reaches PASS or
NOT_NEEDED. An incomplete acquisition may return its own sessionId without
a data PFD, to let the same caller request completion.

Application host: drain and close native data FD first; retain its same live
Shizuku binding and OuterCarrierAppOwner for retry. Only terminal cleanup
allows normal unbind. Service destruction attempts the recorded owner once;
no cross-process ownership recovery, global reset, persistent state or
permissions change is added. A prior killed legacy owner may leave a global
flag without reliable ownership history; do not claim automatic restoration.

Virtual: only positively observed singleton named own active TAP with valid
own control FD permits type7 Stop. Empty and independently confirmed idle
does not send another Stop. Empty-but-not-idle/foreign/unknown state is not
proof of ownership. Retain current own control FD until own Stop is confirmed.
Legacy: skip already completed exact own request release, FD closure, tracker
removal and flag restore; re-observe only pending stages. Restore the flag
only for this session's proven OFF baseline when actual own kernel/Tracker
records are gone and no other candidate/request/shared resource is observed.
A reused interface name after own disappearance is not owned.

Isolated stock Android33/36 fixture injects one failure of our own Java
invocation; actual system TAP, request/Stop, tracker and restoration are real.
Fixture also exercises normal destroy of a fresh real owned session, and
Android36 confirmed prior owned Stop without issuing another type-level Stop.
The in-process AIDL stub drives the real provider; not a claim of actual
Shizuku IPC for the fault-injection scenario. H3447 covers normal ordinary-app
Shizuku FD handoff separately. No changes to cold TLS/TCP-like/TLS-like,
Rust packet path, original Root defaults or other app network policy.

```feature-impact
{
  "kind": "none",
  "ids": [],
  "reason": "Experimental internal outer control provider still not enabled in product; isolated fixture only and no change to existing Root or protocol behavior."
}
```
