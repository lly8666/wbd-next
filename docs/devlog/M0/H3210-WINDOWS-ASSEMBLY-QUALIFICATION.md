# H3210 Windows same-source build correction and qualification
H3208 Windows failed before native Rust compilation: source-lock correctly rejected a pre-existing stale Go overlay manifest after Linux server changes. Read every 172 overlay blob reference at the exact H3208 source; exactly eight Linux Go source/test blob IDs had changed, zero unreadable. Update only those result_blob receipts to the actual unchanged current source objects; no Go product content or integrity verification is changed. H3208 Linux/Android builds independently passed; H3209 old frozen Windows pressure dependency was blocked, not a business result. Rerun exact native Windows+Linux with all functional modes and 64B real UDP 31/62/94kpps, existing one TCP, whole allowed CPU vs single allowed original Go/Rust process core, actual offer qualification and original active-drop/extra-RX observation. No reserve or A4 Windows scheduling change.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Reconcile eight exact pre-existing Linux Go overlay object fingerprints in Windows source-lock assembly manifest; no Go source or verification-policy change."}
```
