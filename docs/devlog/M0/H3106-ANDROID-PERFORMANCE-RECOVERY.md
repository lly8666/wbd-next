# H3106 Android 性能默认值、重连与设置整理

```feature-impact
{"kind":"updated","ids":["android-root-client","android-root-tether","game-lanes"],"reason":"Record the Android Bionic ISA-L build, bounded joined network recovery, Android-local Game keepalive, and retired sharing diagnostic UI, with no protocol or NAT expansion."}
```

产品源码为 `354b3acbf6780dbda4af8c65c8e02c1f75a5b5d7`；后续提交仅为受控验收入口及功能记录。
本版 Android 最低安装版本仍为 API 28（Android 9）。不把安装兼容等同于
每个厂商内核支持 Root、GSO 或共享；原有自动分享仍按 Android 16 能力门控。

- NDK r27c 直接编译并静态链接 v2.31.1 ISA-L 的 erasure_code，ARM64 与 x86_64
  分别使用自身的运行时指令分发。无 glibc 和额外系统动态库依赖。既有短符号／异或及
  scalar 支路不改，FEC 线协议、参数、TLS 和认证不改。
- Normal Off 实际 worker 的 M1 发包池为 2048 项，每槽 2048 B，TUN 输出队列为
  2048 包。这两项不开放 UI；Game 自身的工作池不变。外层重传默认开，
  导入已显式保存的「关」仍尊重。Android 会先核验本地 TUN 10 字节 VNET 头；
  默认使用 Rust 到本机的 GSO，老内核不支持则在建链前回到普通包；
  不启用内核到 Rust 的 GSO 或 Android AF_XDP。
- 前台模式只趁页面可见发起自动重连；后台可在现有前台服务通知仍运行时执行。
  自动选网观察新默认 Network，手选仍可用时不主动漂移。保留已经授权的配置；
  旧 native owner 完整停止后，才在新链路按原始启动 DNS 解析，最多尝试三次。
  只重试建链前可辨别的网络或 DNS 暂态，不重试认证拒绝、Root 拒绝或一般连接错误。
  两种模式的设置均是下次连接生效，手动断开仍能即时取消等待；不强行保活系统杀掉的进程。
- Game2 / Game4 的 Off 和固定 FEC 使用原有受认证 HealthClock。留空照旧；
  自选随机秒区间最多 30 秒，留出现有服务端 90 秒认证空闲窗的余量。
- 主页采用深蓝绿底、浅色通道单标的自适应图标，适配圆形和新版系统主题样式。
  从设置退役旧兼容入口和「记录一次共享路径」，不删底层现场诊断和自动共享。
- Android 共享的 IPv4 MASQUERADE 是 Linux 服务端 Full Cone 后面的第二层 NAT。
  仅打开服务端 Full Cone 不能把陌生公网对端的包自动交给热点或 USB 客户机。
  未来如开发，需在 Android 侧增加显式选择的 UDP 映射，只针对已接管共享接口、
  已由该客户机建立的映射和有效租约，随停用或超时清理。本版保持当前入站行为。
  DNS 防漏、外层 IPv6 与普通 App IPv6 的边界原样保留。

## 确切成品和验收

原签名 ARM64 APK：[构件](https://github.com/lly8666/wbd-next/actions/runs/50763258016/artifacts/17421990572)；
包名 `org.wbdnext.rootclient.h3106performance`，版本 `0.3106`，minSdk 28。
SHA256 `6800f4ae6ff0e9000c3d18c1db863f80239a3cd772137670a775cb2ab77e83ca`；
APK v3 实测签名通过，包中的三份 ARM64 ELF 的 LOAD 最小对齐为 16 KiB，
核对 native 资产及 ISA-L 授权文本。本轮没有重签原 APK。

- [Android 16 性能和设置](https://github.com/lly8666/wbd-next/actions/runs/50763258016/artifacts/17421298217)：
  Normal Off/Fixed6、Game2/4 Off/Fixed6 的六组自有 IPv4 业务、DNS
  和 Stop 全过。六组 TUN 2048、10 字节 VNET、本机写入侧 GSO；
  Normal Off 读回 M1 池 2048，外层重传启用。Game 四组的 1–2 秒稳态
  保活实际发出，Game2/4 Fixed6 分别计到 2/4 个 ISA-L TX 编码组。
  不是吞吐倍率或 ARM64 手机实测。另通过主界面及两个重连选项互斥，
  检查退休的设置不显示，保留自动共享。
- [热点和域名分流回归](https://github.com/lly8666/wbd-next/actions/runs/50763258016)：
  两组 Android 16 自有线测，模拟热点/USB 下游，IPv4 ICMP、UDP、TCP、
  托管及分流 DNS、外层 IPv6 与 Stop 恢复通过。没有真实 Wi-Fi 射频或 USB 网卡；
  其中一组的外部 IPv6 DNS 负例夹具没有可用正对照，不算该用例通过。
  对应 Linux 内核共享／DNS 回归也通过。
- [Android 9 与第二层 NAT](https://github.com/lly8666/wbd-next/actions/runs/50763618768)：
  首次 API28 的旧默认镜像缺其额外的 Preview 许可；改用标准 Android SDK 许可的
  API28 x86_64 Google APIs 镜像，**同一个签名构件**安装、启动、设置均通过。
  受控 Linux 三节点 UDP 正反对照证明陌生源已到共享网关而未到下游，
  给该实验五元组明确转发后正对照通过；未增加产品入站规则。
- 另用 API28 Bionic 独立执行 ISA-L 270 组编码对照：x86_64、
  QEMU ARM64 Cortex-A53（NEON 无 SVE）与 max（SVE）均与基线字节一致。
  这不等于 Android 9 ARM64 实机执行完整业务。

真手机 A↔B 默认网络重连、实体 Wi-Fi/USB 与厂商省电/Root 管理器未实测。
仅前台选项在 WBD 页面可见时发起，后台选项可锁屏或切到其他 App，是否允许
划掉最近任务后保留连接仍取决于「后台常驻」。本版是完整停旧再重拨，不承诺无缝迁移。
