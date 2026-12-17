# H3013 — 原生 IPv6 代表性压测、真实 WinForms 与启动填充闭环

**当前核验产品** `91c030c45963edb0d75ff49143f81e8f51aad8cb`。H3008 [49960422316](https://github.com/lly8666/wbd-next/actions/runs/49960422316) 三种原生构建与 11/11 业务组合全绿，下载、复哈希并核对原 EXE、DLL、Linux x64/arm64、应用及 Stop。H3011 的功能卡超长按 H2960 先归档后缩减，保留历史，不改规范。

## WinForms 与服务器监听

实际 Windows 原按钮 4/4：IPv6 Normal（填充关）、Fixed6（开）、Auto（物理 A 无记录后选 AAAA 且界面显示选中 IPv6，填充开）、Game2 Fixed6（开）。验收了服务器地址栏接受裸 IPv6、旧域名配置保留、配置保存重开、连接时传给原 Go、OS 生效 MTU、真实 TCP/UDP 和断开清理，并非只跑 config dry run。另有 Windows 原 CLI IPv4 Fixed6 开回归。原 IPv6-only 指外层，不增加内层 IPv6。

原 Linux CLI 与管理入口**默认只绑定一条具体 IPv4，不是双栈，不默认监听 IPv6**。[H3007 49960059023](https://github.com/lly8666/wbd-next/actions/runs/49960059023) 双栈 NIC 同时有 IPv4 和 IPv6：默认、显式 IPv4、显式 IPv6 共 6 个真正 TLS/Rust 正例，18 个可达但未选中的地址只观察到探针进入，无 SYNACK，Stop 后资源恢复。未改变当前绑定策略。要用 IPv6，Linux 服务端 CLI 指定 `--local-ip <裸 IPv6>`，管理配置 `listen` 用 `[IPv6]:443`；客户端 TLS 名称独立。此监听证据的产品是 H3003 `b3c3b3eee`，H3008 不改监听配置语义。

## 启动填充修复

H3006 [49959755749](https://github.com/lly8666/wbd-next/actions/runs/49959755749) 在 IPv4、IPv6 均复现：Windows Fixed6+flows 先完成原 TLS，然后原生启动检查错误拒绝已有选择。H3008 修复为复用原有的 FEC 业务源记录填充；校验包、重传、外层 TCP-like/TLS-like 建链及排序不变。Linux 不受 Windows 拒绝影响，但默认混合模式少传一项现有外层 MTU，另有 Normal 因不启用 FEC 而漏记实发收据。两个均修；真实 Linux 原客户端和服务端 Normal/Fixed6/default mixed 各两架构 6/6 通过。

在专用转发口做短窗口实际抓包，验证原 TLS、外层 IPv6 MSS=1400、Fixed6 IPv6 完整 IP 不超过 1460、两端 TUN 1355；同时核对加密 owner 已接受的填充收据。Windows GUI Fixed6 开：Windows 54 条/7,126 B，Linux 59 条/8,358 B。Auto 和 Game2 最高 FEC 开均正数。H3012 [49961757125](https://github.com/lly8666/wbd-next/actions/runs/49961757125) 同版、同模式 Fixed6 关的 Windows→WSL 和 Linux x64 原业务、抓包均通过，双方填充均 0 条/0 B。加密长度不单独当作填充证明；只保留汇总，不上传原始报文。

## 代表性实际压测

每组 60 秒单 TCP 目标 80 Mbit/s + 混跑 100 pps UDP 回显，GE20 使用最高 Fixed6，约 400ms 注入 RTT。每组实际 SHA/EOF、Stop 均吻合。以下是接收应用速率、窗口最长 TCP 无新字节时间、成功 UDP 回显 RTT p99，**不表示 TCP 连接断开**。

| 平台与场景 | 实收 Mb/s | 最长空窗 s | UDP RTT p99 ms |
|---|---:|---:|---:|
| Windows IPv6 Normal 无损上行 | 79.98 | 0.022 | 2.51 |
| Windows IPv6 Fixed6 GE20 上行 | 78.90 | 0.786 | 473.96 |
| Windows IPv6 Fixed6 GE20 下行 | 79.06 | 0.844 | 481.17 |
| Windows IPv6 Game2 Fixed6 GE20 下行 | 46.66 | 0.750 | 433.47 |
| Linux x64 / ARM64 IPv6 Normal 无损上行 | 80.01 / 80.01 | 0.009 / 0.009 | 0.83 / 0.70 |
| Linux x64 / ARM64 IPv6 Fixed6 GE20 下行 | 45.14 / 45.17 | 0.833 / 0.771 | 465.40 / 465.88 |
| Linux x64 IPv4 Fixed6 GE20 上行 | 79.73 | 0.905 | 466.89 |

Windows 压测为 [H3010 49961350676](https://github.com/lly8666/wbd-next/actions/runs/49961350676) 的 91c030c45，四个 QPC 实发 5998–6000；Linux 保留 H3007 的 b3c3b3eee 5 组。H3007 的 Windows 首轮 UDP 仅 64pps，当作发生器限制，H3009 则是新版源码锁正确拒绝旧构件，不计两轮为合格压力。不同产品 SHA、VM、方向或时钟不做性能归因；并非不限速、长时间、实体网卡测试。

[结构化证据与逐场索引](../../evidence/M0/20261217-H3013-IPV6-VERIFY-SUMMARY.json)。仅实验分支与受控 runner，未合 main、发布或部署。

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp","startup-flow-padding","gui-config-feedback","dns-split-ipv6"],"reason":"H3013 — 原生 IPv6 代表性压测、真实 WinForms 与启动填充闭环"}
```
