# H3448 Android frozen ABI preflight — 2027-01-02 UTC

- Product code: `71b38bc02b114140f06fb90e31532fe6fbbf9243`; workflow source: `1eab828c1128765a2e4c145fa50c5721291d9ec2`. The workflow required no diff from product freeze under `crates`, `r0`, or `tools`. The only new code is the CI workflow (temporary script generated in runner).
- Actions [53331988163](https://github.com/lly8666/wbd-next/actions/runs/53331988163): both jobs succeeded.
  - arm64-v8a: job 165164444066, report artifact 18479561317.
  - x86_64: job 165164444336, report artifact 18478199153.
- Original pinned Go a7a82db31fe736ffedee330795a3234d358f1984, Go 1.23.12, Rust 1.85.1, NDK 27.2.12479018, API 26, pinned native ISA-L archive compiled for its Bionic target. Actual feature-on wbd-engine release DSO, rather than a stub; actual Go original assembly and installed virtual cold gate, compiled as an Android test executable with external cgo linking. Both jobs checked 12 explicit registry exports, real Go dynamic registry imports including register_fd and stop, DT_NEEDED for libwbd_engine.so, architecture, absence of glibc and 16 KiB-compatible ELF LOAD alignment.
- Scope: real cross-link evidence only; no runtime test or APK, no synthetic JNI bridge or authenticated-entry activation, no claim of product readiness, data-plane operation, performance, or actual 16 KiB device runtime. H3452 independently verifies the full actual product host.
