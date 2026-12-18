# M0 H3050 — Android IPv6 selected-network startup

- Prior product `2dd5e59ccc614d806fae37beeef389be3173ab06` H3049 on Android 36: a reported working IPv4 session reached authenticated lease and application IPv6 guard, then Stop removed both and cleaned owner state. Subsequent attempts failed immediately after native artifact staging and before argument-build/Root request; no evidence of IPv6 SYN, lease or guard in those new attempts.
- The Java startup path revalidates network, cold-resolves on the selected Android Network or preserves the explicitly configured bootstrap, and chooses source address before launching the native owner. Existing H3049 hosted IPv6 acceptance exercised the native CLI, not this previous Java pre-start path. The handset receipt did not identify the chosen address type, network transport, or failing pre-start substep.
- Qualify actual Android selected-network Java decisions for IPv4/IPv6 literal and private AAAA-only DNS, and keep the native protected App IPv6 and IPv4/DNS acceptance intact. Report synthetic/control separately from ordinary real handset Root Manager and service.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Scope Android client IPv6 startup selection, safe lifecycle evidence and separately installable candidate; no carrier or desktop change."}
```
