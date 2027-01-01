# RouterOS 7.21.5 ordinary socket capability check — 2027-01-01

[Actions 53094808092](https://github.com/lly8666/wbd-next/actions/runs/53094808092), job 164414285668, artifact 18384146291, SHA256 `967fd6b2a43f428324ead1e4e5404acbe31b8bd53a9f8b336ca64bbdfeb69e27`. Disposable CHR x86 7.21.5 inside a supported KVM CI guest; standard container import and a single ordinary UDP socket. No WBD service, packet traffic, live router operation, container capability change, global parameter or firmware change.

Actual readback:
- ordinary receive socket default 212992 B; request 4194304 B, effective 425984 B, success;
- existing effective CAP_NET_ADMIN indicated present;
- documented force option on that existing disposable ordinary socket: EPERM (errno 1), effective unchanged 425984 B;
- diagnostic exit and owned CHR stop completed. Actions SUCCESS means the capability test completed, not that force was supported.

This confirms the exact stock 7.21.5 container contract does not permit the requested force operation even though the process reports the relevant effective capability. The precise reason may involve namespace or host policy; this test does not establish which. Do not infer that assigning unrelated capabilities or bypassing the container/kernel restrictions is justified. No product modification. Higher-capacity supported environments remain valid alternatives if actual measured receive pressure warrants them.

Reference: [Linux socket(7)](https://man7.org/linux/man-pages/man7/socket.7.html) and [MikroTik Container CLI reference](https://manual.mikrotik.com/docs/cli-reference/container/).
