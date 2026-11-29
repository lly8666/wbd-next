# OpenWrt ARM64 client

The native Rust Linux aarch64-musl `wbd-engine` and codec build can be validated
in Actions. An actual OpenWrt client also requires the **same-source public
original-Go authenticated client**, the target libc/loader compatibility and
TUN/AF_PACKET/raw permissions. They are not established by Rust cross-build.

This opt-in OpenWrt package does not auto-start, change the host network, or
store credentials. It consumes explicit source-locked product artifacts from
an approved build rather than compiling/fetching floating code in an OpenWrt
package phase. Provide `WBD_ARM64_STAGE=/absolute/path` containing:
- `wbd-v4-client` — target AArch64 musl public Go TLS client
- `libwbd_engine.so` — ABI-compatible target AArch64 musl Rust owner
- `SHA256SUMS` — exact hashes of both files

Copy `openwrt/package` into the OpenWrt feed, build with the SDK for aarch64,
then validate the resulting .ipk on a real OpenWrt device (or qualified image).
`@TARGET_aarch64` may need to be adjusted to a board's actual OpenWrt TARGET
symbol; do not claim that a generic Linux build is a working router package.
The client requires `/dev/net/tun`, an actual underlying interface, raw socket
permissions (CAP_NET_RAW/root), `ip`, and a matching C runtime.

**No service autostart:** original-Go V4 CLI currently takes a password as a
command-line argument. It is inappropriate to generate a procd service that
publishes credentials via process argv. Add a tested fd-based secret input and
owned procd Stop before enabling auto-start; do not substitute hard-coded
test keys. Credential verification and real bidirectional kernel traffic must
PASS on the target, otherwise OPENWRT_PRODUCT=NOT_RUN.

PLAN027A（2026-11-02）：UCI唯一外层完整IPv4 IP MTU为 `outer_mtu`，
默认1460（无L2，最大可显式1500）；init只透传 `--outer-mtu` 给同一
Linux V4冷预算，绝不能把它作为TUN内层MTU。此包仍未通过OpenWrt设备原生
认证/OS读回/Stop测试，默认配置 `enabled '0'` 不变。

## H2208 short RouteKey caching (opt-in)

In the disabled UCI client, `route_key_short_file` points to a **0600** local 8..32 ASCII-alphanumeric secret file; no secret bytes belong in UCI or procd argv. Linux Go resolves it once using v2 4096-iteration PBKDF2 and keeps the 32B key in `/etc/wbd-next/private/route-key-v2.json` (parent 0700, file 0600), reusing it on every restart. Key changes rotate the cache. Older 32B hex-file deployments set `route_key_short_file ''` and `route_key_file` to their original protected hex file. Actual OpenWrt device/JNI connection remains NOT_RUN; do not auto-enable the service.

## H2590 native TCP launch configuration

The disabled UCI client now passes `mode` (normal by default), `fec_profile`, `game_fec` and `outer_mtu` to the same Linux CLI. Original TLS supplies the authenticated client /32, and the persistent installation identity is `/etc/wbd-next/private/installation-id`. Old manual tunnel-ID/TUN-IP launch is not the new default Rust TCP topology. No inner MTU is user-set. Same-source physical OpenWrt execution, including kernel EDT support, remains NOT_RUN.
