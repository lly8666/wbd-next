# H3106 Android 性能默认值、重连与设置整理

```feature-impact
{"kind":"updated","ids":["android-root-client","android-root-tether","game-lanes"],"reason":"Record the Android Bionic ISA-L build, bounded joined network recovery, Android-local Game keepalive, and retired sharing diagnostic UI, with no protocol or NAT expansion."}
```

产品源码为 `8ddc97d73f3a3f14a677976cd412856724f62f88`；后续提交仅为受控验收入口及功能记录。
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

验收入口：[双 ABI APK 与 Linux 回归](https://github.com/lly8666/wbd-next/actions/runs/50761767434)；
另用同源 amd64 签名 APK 验证 Android 9 安装/设置，Android 16 实际业务、
Game 保活与共享 DNS。真机 Root 管理器、厂商热点/USB 和实际手机切网需要独立验证。
