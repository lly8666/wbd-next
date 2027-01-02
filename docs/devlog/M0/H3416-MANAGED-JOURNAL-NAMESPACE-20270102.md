# H3416 WBD managed Linux journal namespace (2027-01-02)

The existing H3414 optional bare Linux logging stays unchanged. Native installed managed WBD service now writes two product-owned drop-ins: `/etc/systemd/system/wbd-next.service.d/10-journal-namespace.conf` and `/etc/systemd/journald@wbd-next.conf.d/10-wbd-next.conf`. They assign the wbd-next namespace, persistent journal target 32 MiB (file 4 MiB), runtime journal target 8 MiB (file 1 MiB). The system-wide journal is not reconfigured or restarted. Standard `wbd-next logs` reads the dedicated and default service event namespaces with the same last-80-lines interface. Reinstall reuses the exact two files and reloads an active dedicated journald instance. Native full uninstall stops WBD and its owned namespace, removes the exact drop-ins and matching machine-id namespace directories, leaves unrelated drop-ins and default journal untouched.

No changes to TCP-like/TLS-like/TLS1.3 admission, data records, routing, TUN MTU, FEC, scheduling, Linux bare log file, Windows or Android behavior. The journal limits are systemd retention targets, not byte-exact hard caps; active journal files may exceed instantaneous target.

Testing: frozen H3414 default private gateway baseline is separate H3415; H3416 candidate uses actual native installed systemd service on x64 and ARM64, real authenticated ChaCha/XOR clients, default gateway, public-direction exact TCP/UDP test, journal rotation, existing CLI/PTY and abnormal-exit recovery, upgrade and clean uninstall twice. Results pending.

```feature-impact
{"kind":"updated","ids":["server-management-cli","linux-bounded-log-file"],"reason":"Independent WBD managed systemd journal namespace and exact two-file install/uninstall lifecycle; standalone optional file log unchanged."}
```
