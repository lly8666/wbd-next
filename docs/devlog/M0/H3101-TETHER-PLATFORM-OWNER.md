# H3101 Android Root Wi-Fi／USB 兼容层

```feature-impact
{"kind":"updated","ids":["android-root-tether"],"reason":"Adapt the VPN Hotspot Android forwarding-owner, scoped firewall/translation chains and platform route ordering to the original WBD TUN, and stage already-active shared interfaces before the unchanged native connection."}
```

原 0.3099 手机证据：自动和手选都只读回规则，零真实去程、回程和新 NAT；
手机主人确认也不是固定某种 FEC。旧成功分支在原生建链前准备活动共享接口，
而 0.3099 的手动入口只恢复规则顺序。H3101 把生命周期和实际路由布局一起重做，
而不是再让用户每次切单个设置验证。

参考 Apache-2.0 的 [Mygod/VPNHotspot](https://github.com/Mygod/VPNHotspot/tree/8e5f6f72a1b9c9f47c08b419097342dcc4dfdc36)
的 [路由生命周期](https://github.com/Mygod/VPNHotspot/blob/8e5f6f72a1b9c9f47c08b419097342dcc4dfdc36/docs/vpnhotspotd/routing.md)，
按 WBD 现有 Android Root/Go 实现适配，不把其 Kotlin/Rust 业务、VPN、
IPv6 NAT、管理 DNS、系统 IPsec 策略或客户端授权模块引入 WBD。

- 当启动前 Android 已确认活动 Wi-Fi/USB 接口时，在 Android 专用原生入口先
  建立 Android `netd` 的具名共享转发请求，准备可确认已停的硬件加速与
  已识别的软件加速。原 Go 的建链、TLS、认证及 FEC 调用未改。
  未知硬件状态不冒充软件路径；`ndc` 不可用时不写全局 sysctl，只承认现有
  已启用的 IPv4 软件转发。
- Android 核实的 L3 接口及其实际桥成员作为一个生命周期；只暂停该组内
  已识别、可恢复的 AOSP tether 上行 hook，不动载体或普通 App 的接口。
  新加入的客户机不用重复改规则，接口确实变更才按原范围撤销重建。
- 用 WBD 自己的 per-slot IPv4 FORWARD／SNAT 链，准确限定共享口↔WBD TUN、
  所选网段及已认证的租约。每个 IPv4 表以单次
  `iptables-restore --noflush` 成组提交，网卡绑定保持精确。默认在 Android 16
  本地网络与原共享出口两个策略优先级之间；手选保留前面的老 IPv4 选路。
  保留原 DNS 路径、IPv6 边界、载体与直连分流。未借用其不可判归属的
  全局 netd NAT 注册。异常和 Stop 精确移除本次链和具名请求，不清系统表。
- 默认不测包。设置中的“记录一次共享路径”可随同一次实际联网试用；
  停止后导出即可，避免另装诊断包或重复测试开关。

## 原成品和对照

- 冻结 `7c21135b4dc3a4380336c7c79a83aafcdca76b19`，[双 ABI 原构建](https://github.com/lly8666/wbd-next/actions/runs/50716758398)、
  [原 ARM64 APK](https://github.com/lly8666/wbd-next/actions/runs/50716758398/artifacts/17402364570)。
  包名 `org.wbdnext.rootclient.h3101tether`，0.3101，9098662 字节；SHA-256
  `78081120fc5bb067d4d62ff17ddd80fadfd56f7f88a42df6c1030faaf3517633`。独立核对原签名 v3、已签 Android 清单、两种
  AArch64 原生载荷的哈希；未改包或重签。
- [Android 16 实际流量回执](https://github.com/lly8666/wbd-next/actions/runs/50716850627/artifacts/17402599295)：
  已开启 Wi-Fi 类型下游在原生 GO_ENTRY 前得到平台具名转发请求，并用
  原外层 IPv6 建链成功；另组 USB NCM 类型在同一 IPv4 载体启动后自动接入，
  自动自有链早于夹具的旧终止链；切换手选的早 RPDB 仍保持同一载体。
  两组 Fixed6 都有真实客机 ICMP、47/1200 字节 UDP、6553 字节 TCP/EOF、
  晚来客户机、实际输入/转发计数、并按设定 DNS UDP/TCP 上游回包；
  撤销后无自有私链，并恢复原共享。旧 Android 共享链没有被清空。
- [同源 Linux 内核验收](https://github.com/lly8666/wbd-next/actions/runs/50716850627/job/156499864353)：
  实际自动转发和 NAT 计数、单表中途失败的回滚、具名转发保留 Android
  本身的持有者、IPv6 阻断/撤销及现有路由回归；另有桥成员的精确暂停/恢复
  单测只观测批准的范围，不碰第三方接口。
- Stock Android 下游依然是受控 L3 夹具，未声称实体 Wi-Fi/USB、厂商
  快路径及其本地 IPv6 已实测。用 0.3101 同一设置做一次自动共享即可；
  旧包必须先停。需要时把“记录一次共享路径”放在同一轮，成功不需要导出。
