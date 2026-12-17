# H3033 — server default Full Cone with explicit CLI/managed opt-out

User authorizes changing the Linux server default to on. Base `96f44ccdc6b915be0188e52d5d0d329b1e9e59a9`; H3032 prior PASS is for the old default. Actual IPv4 UDP remains confined to the original authenticated TUN/business and selected underlay. Client/WinGUI, outer framing/TLS, IPv6 NAT, RAW and non-UDP logic do not change. No main merge, public deployment or release.

Native `wbd-v4-server --full-cone=false` restores historical IPv4 MASQUERADE; `--full-cone=true` is explicit enablement and omission inherits on. Managed `server.json` omits the field for the product default and preserves explicit `false`. The managed menu persists the option; a `serve --full-cone=false|true` CLI override wins for that run without rewriting the file. `config check` validates inputs, not installed kernel features.

If a selected NIC has no usable IPv4, an inherited default cannot apply and records NOT_APPLICABLE without weakening the IPv6 listener. Explicit enablement on that NIC produces an actionable error. For usable IPv4 use the explicit IPv4 listener address or the first usable ordered IPv4 interface address. Missing backend with usable IPv4 is an error with nftables/NFQUEUE requirements and opt-out guidance rather than a hidden fallback.

Acceptance intent: current-source original CLI/config units and actual managed Full Cone/default omission; explicit JSON off and JSON true overridden by CLI false through native WAN. Preserve H3032 checks on endpoint-independent mapping/filtering, no mapping, two identities, expiry and owned Stop/restart on the scoped deep profile. No performance or physical claims. Runtime NOT_RUN at source freeze; arm coverage separate if applicable.

```feature-impact
{"kind":"updated","ids":["linux-server-udp-full-cone-nat","server-management-cli"],"reason":"Default-on scoped IPv4 UDP Full Cone, explicit managed JSON and native or managed CLI precedence/opt-out, and non-applicable IPv6-only handling."}
```
