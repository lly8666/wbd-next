# H3108 Android 9–16 兼容性

```feature-impact
{"kind":"updated","ids":["android-root-client","android-root-tether"],"reason":"Enable verified Android 9–15 sharing observation without hidden APIs, retain the public Android 16 callback, and qualify the exact APK across SDK 28–36."}
```

## 平台差别

| Android | API | 观察共享状态 |
| --- | --- | --- |
| 9 / 10 | 28 / 29 | Root 定向读 `dumpsys connectivity tethering --short`；该参数只请求共享段 |
| 11 / 12 / 12L | 30 / 31 / 32 | 优先 Root 的独立 `tethering` 状态服务 |
| 13 / 14 / 15 | 33 / 34 / 35 | 同上；广播注册使用 Android 13 的显式 flags |
| 16 | 36 | 公共 `TetheringManager` 回调；不可注册时仍可用 Root 状态路径 |

正式 [TetheringManager 公共 SDK](https://developer.android.com/reference/android/net/TetheringManager) 是 API 36；
[Android 11 AOSP 系统 API 清单](https://android.googlesource.com/platform/frameworks/base/+/refs/heads/android11-release/api/system-current.txt)
已有同名系统接口，不是旧系统普通应用的公共 SDK 承诺。
Android 9/10 的兼容布局来自 [ConnectivityService](https://android.googlesource.com/platform/frameworks/base/+/android-9.0.0_r30/services/core/java/com/android/server/ConnectivityService.java)
及 [Tethering.dump](https://android.googlesource.com/platform/frameworks/base/+/android-9.0.0_r30/services/core/java/com/android/server/connectivity/Tethering.java)；
Android 12 的独立共享模块使用 [同一活动状态格式](https://android.googlesource.com/platform/packages/modules/Connectivity/+/refs/heads/android12-release/Tethering/src/com/android/networkstack/tethering/Tethering.java)。

不调用旧版隐藏方法，不新增权限，不按网卡名称猜热点。系统广播与内核网络事件只负责唤醒；
每次从当前系统状态核对 Wi-Fi／USB、活动标志和真实本地接口，再沿用 0.3107 的硬件加速、
IPv4 转发、DNS、IPv6 阻断与 Stop 流程。选择状态源按能力而非版本猜测，缓存成功的来源，
不缓存已接管资格。无法核实则不装共享规则，保留 Android 原共享；手机自身隧道可以照常使用。
Full Cone 默认关，且只限原有已接管 IPv4 UDP；内核接口不具备时保留普通 NAT。

其余版本差别仍通过公共 API 门控：Android 9 可以使用 Private DNS 的公开状态；Android 10+
才使用 `DnsResolver` 的同 Network 额外 AAAA 查询；Android 11+ 才读取公开 NAT64 前缀以验 CLAT。
旧版「跟随系统」只复用该物理网络的本地 IPv4 DNS 规则，不再调用较新的 `IpPrefix` 构造函数或
`RouteInfo.hasGateway()`；诊断 MTU 在 Android 9 改读实际接口。没有改变 DNS 上游或 DNS 防泄漏处理。
Android 9/10 的仅 CLAT 且服务器仅 IPv4 场景不声称支持，IPv6 服务器仍沿用原路径。
Android 13+ 通知权限按需申请；现有前台服务声明不变。握手、认证、普通应用 IPv6 数据禁止、
DNS 方式和切网重连时序均不改。

## 验收边界

API 28–36 的 AVD 作业分别记录 APK 安装、实际设置点击、系统共享状态读回与 Root 原生普通
App TCP/UDP 数据，不把任一项代替其他项。API 32 单列。实际共享转发另跑独立 Android
内核和可控下游；夹具中的 Wi-Fi／USB 注册信息不等于实体热点、USB gadget、厂商加速层、
生产 Root 管理器或运营商切网。每个作业的 JSON 以实际命中为准。
