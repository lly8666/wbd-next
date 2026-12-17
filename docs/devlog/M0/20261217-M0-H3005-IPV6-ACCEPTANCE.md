# H3005 — 原生 IPv6 外层功能验收（实验分支）

**产品 SOURCE** `b3c3b3eee003a7d19da0d28352d2bc088e6a0284`。Linux 两种原生架构和 Windows 用同一源码。H3004 只改夹具与验收；原应用、协议、驱动及产品构建路径未换。记录提交不是新产品。

| 受控平台 | IPv6 外层 | IPv4 回归 |
| --- | --- | --- |
| Linux x86_64 原生独立客户端、路由器、服务端、应用 | 7/7 | Normal 1/1 |
| Linux arm64 同一拓扑 | 7/7 | Normal 1/1 |
| Windows x64 WinXDP 客户端 + 同机 WSL2 路由器及 Linux 服务端 | 7/7 | Normal 1/1 |

IPv6 含 Normal、Fixed6、Auto、Game2/4 关闭 FEC 及各自最高档 FEC。H3003 [49956554776](https://github.com/lly8666/wbd-next/actions/runs/49956554776) 23/24，原批次 FAIL 保留；Windows Auto 首次在物理 DNS 超时。H3004 仅更正受控 DNS 网关身份，重用该批相同 EXE、DLL 与 Linux 包，不设置 IPv6 静态邻居。[49957943015](https://github.com/lly8666/wbd-next/actions/runs/49957943015) 单项通过，捕获 772/772 帧、内核丢包 0。三平台 Auto 均由受控实际 DNS 返回 A 无记录，再按 AAAA 选择 IPv6。H3001 编译与 H3002 夹具失败另有原始收据。

逐包件复核 GitHub 摘要、ZIP CRC、两种 Linux 三件套与 Windows 两个二进制哈希。24 组各双向 TCP 上 65,573 B / 下 131,101 B，SHA256 与 EOF 对应，UDP 4 对含近 MTU，均有双端 Stop。48 条 TLS 首飞按 lane 校验；不把首飞当作完整握手证明，另有真实认证后的业务和系统接口读回。外层 IPv6 1460 时 MSS 1400，Normal / FEC / Game / Game FEC 内层 1369 / 1355 / 1353 / 1338。Linux Fixed6 另用 1280，MSS 1220、内层 1175。IPv4 Normal 1460→1389。

独立 [49957948247](https://github.com/lly8666/wbd-next/actions/runs/49957948247) 核对同一产品的原 WinForms 保存、重开及 Go/Rust 检查配置：IPv6 Normal 1460→1369、1280→1189、1279 拒绝；IPv4 1460→1389；域名留待真实物理解析。非 GUI 在线点击连接验收。

入口：Linux 服务端 `--local-ip` 选族，客户端 `--peer-ip` 填裸 IP 或域名（域名配数字 `--dns.direct`）；Windows 服务器地址或 `--server-ip` 填裸 IP 或域名。TLS 名称独立，IPv4 内层及原 IPv6 skip 不变。MTU 取配置、实测物理上限、协商 MSS/记录上限及实际模式，不增加内层可调参数。

[汇总与逐组索引](../../evidence/M0/20261217-H3005-IPV6-SCOPED-ACCEPTANCE.json)。本次止于功能 CI，非物理网卡、在线切网、跨机性能或 GUI 实连证明；不合 main、不发布、不部署。

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp","dns-split-ipv6","path-mtu-budget","gui-config-feedback"],"reason":"Record the exact native product’s 23+1 functional qualification and separate original WinForms configuration result without promotion."}
```
