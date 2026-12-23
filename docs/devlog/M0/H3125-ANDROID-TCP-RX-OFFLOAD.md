# H3125 Android TCP RX offload · 实验分支待验证

基线 82529fdd5b9422aeeb800e203688012105b62f6d。用户真机 H3124 蜂窝 IPv6 失败。服务器收到 SYN 并返回 SYN-ACK，手机独立观察口 13/13 标记 CSUMNOTREADY，Go 冷入口有 13 次校验拒绝。两条连接的抽样校验字段均为相应 IPv6 TCP 伪首部折叠和。保留实收 MSS，不硬编码地址、长度、接口名或机型。原始诊断及抓包留在本地。

- Android 产品 AF_PACKET 接收口按消息读 PACKET_AUXDATA。仅 NOTREADY 单独成立且 TCP 校验字段等于本包伪首部未取反折叠和时，使用含该初值的 TCP 字节完成一次反码和。它不能证明抵达驱动前的原始字节完好。无标记、矛盾、辅助数据截断或初值不同均保留原路径。数据截断仍拒绝。
- Go 冷 IPv6 的 L3 与 Ethernet 入口共用处理，涵盖握手、选项、TLS 载荷、关闭包。辅助数据可用时冷读改用 recvmsg，沿用原缓冲、锁和超时。go_w 保留实收字段，因此接受的包仍可显示初值。交给后续读取者的 owned 副本为完成值。IPv4 冷解析原本不因 TCP 校验字段拒收，本次不加额外扫描。
- Rust Android 单收和批收复用同一完成逻辑，覆盖 IPv4/IPv6 纯 ACK 与 SACK。每槽 40 字节原生控制空间。DATA 继续走原快速解析与认证，不重算整个载荷。无新线程、系统配置或额外逐包系统调用。保留所有原有授权、流与代际检查、DNS 和应用 IPv6 限制。
- Linux 桌面/服务端及 Windows 仍用原路径。Linux 若复现相同驱动证据，可复用该元数据处理。Windows 需要其自身接收证据。不得凭字段相似推断卸载状态。

## 下一位测试 agent

1. 按本分支最新精确 SOURCE 组装固定 Go 依赖和 overlay，沿用 H3124 的 suite 拷贝清单。运行 Go TestAndroidColdIPv6PartialChecksum、旧冷端/诊断、race 和私有网络命名空间用例，以及 cargo test -p wbd-platform linux_rx_batch。旧 H3124 工作流锁定只读产品差异，不能直接拿来给新产品判 PASS。
2. 用新资格版本和独立包名打双 ABI Android 包，保留 SOURCE/manifest/hash。分别验证普通成品包、带正确初值的 partial、错误初值、无标记和截断。混合批次、连续读和重复拨号不得沿用前包状态。确认真实握手、TLS、认证、ACK/SACK、双向 TCP/UDP 与停止回收。普通模拟器成功不能证明蜂窝卸载已修复。
3. 真机优先蜂窝 IPv6 连续冷启动 3 次，再测 Wi-Fi IPv6 和 IPv4 对照。Normal Off、固定 6、Game 各做短业务，确认应用 IPv6 限制及 DNS 策略不变。按现有流程留摘要，无需上传原始包。若仍失败先分清接收、握手、认证和稳态阶段。

本次按用户安排仅交付源码与回归用例。编译、Actions、真机、性能均 NOT_RUN。主线游标不变。

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Android AF_PACKET partial TCP checksum completion at Go IPv6 bootstrap and Rust IPv4/IPv6 control receive. Qualification pending."}
```

## 0.3125 资格构建

用户随后要求运行 Actions 并提供安装包。复用 H3124 的双 ABI、独立签名与 API 36 隔离网络流程，加入 Go partial 回归及 Rust 收包测试。原生产品锁定 efe8810；新包名 org.wbdnext.rootclient.h3125rxaux。待本轮结果，未实测蜂窝。

首轮 [51232307396](https://github.com/lly8666/wbd-next/actions/runs/51232307396) Go race 与隔离网测通过。Rust 12/13，保留位异常 ACK 在原解析器拒绝前被完成校验，违反不修改异常头的测试。现在完成前先检查保留位，补充真实头长变化负例，原严格解析保持不变。重建两架构并用新源码验收。

## 0.3125 限域验收

- 精确 SOURCE a390c061f756f7b77b90499522827bde9ebd7bf2，[Actions 51232527830](https://github.com/lly8666/wbd-next/actions/runs/51232527830) 五项成功。Go race 和隔离网络通过，Rust linux_rx_batch 13/13。ARM64 和 amd64 签名构建通过。
- [ARM64 artifact 17620627640](https://github.com/lly8666/wbd-next/actions/runs/51232527830/artifacts/17620627640)，APK SHA-256 b93afd23a2f286cc87a10e8a2ff01a12b8dec7cdf2e9276b22938af7b3b4439a。下载后独立核对 ZIP、清单、嵌入的 Go/Rust 文件、SOURCE、签名和最终文件哈希。
- API 36 x86_64 隔离测试成功，IPv6 外层认证 READY fixed6，普通应用 UID 走隧道 A-only，共享未接管和恢复后的网关 DNS A/AAAA，以及接管后的 UDP/TCP A-only 通过。诊断导出含一次真实和一次合成启动。缺少下游 IPv6 正基线的 managed_ipv6 为 NOT_RUN。模拟器实际辅助状态 n，partial 仅有合成测试，实体蜂窝重试、真实共享及性能均未验。
- 独立目录检查报告安卓功能卡超过 16 KiB。本次压缩描述，保留历史证据引用和未验范围，产品不变。
