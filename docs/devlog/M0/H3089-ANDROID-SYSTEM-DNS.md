# H3089 Android Root 系统明文 DNS

连接就绪后，APK 的隧道、直连和域名分流选项接管设备本机的 UDP/TCP
53。覆盖 App 自带的明文 DNS 和 Android 解析服务的普通查询，而不再用
App UID 去猜系统 DNS 查询的归属。跟随系统不接管。热点转发不是本机查询。

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Route device-originated ordinary Android DNS to the selected IPv4 policy after authenticated Root activation, with no external IPv6 DNS and exact cleanup."}
```

- 以不依赖 IPv6 NAT 的本地 FIB 终止普通查询。即便系统只获知一个 IPv6
  DNS 地址，查询也只在本机结束；每个上游均为 IPv4。托管 AAAA 为空。
  现有 App 非 DNS IPv6 egress 边界不变。
- 现有三种 DNS 上游选择与 TCP fallback 不变。启动服务器域名在接管前沿
  原物理 Network 或显式启动 DNS 解析。关闭撤销本次接管，异常后只恢复
  已退出的本产品旧记录。认证、原生协商、FEC 和 Linux 服务端未更改。
- 不设置、不解密 Android 私人 DNS 或 App 自带加密 DNS。不能把它们写成
  已经托管的明文查询。Android Resolver 的系统缓存刷新单独记录，不等于
  刷新任何 App 自己的 DNS 缓存。
- [Linux 内核原理试验](https://github.com/lly8666/wbd-next/actions/runs/50603431782)
  分辨了新/旧 socket、TCP/UDP、IPv4/IPv6 所需路由与回环源地址。
  明文功能验收见 Android16 自有双 DNS 上游的真实报文对照；不代表 SIM2、
  真机 Root Manager、YouTube 或 ChatGPT 已验证。

候选 APK 已双 ABI 同源构建并通过签名校验；Android16 资格验证仍单独报告，不能以打包状态代替。

当承载服务器自定义 TCP 53 时，不把已认证的 Root 原始承载误作普通 DNS；普通 TCP/53 仍先在本机路由接管。Stop 失败保留原记录与重试能力。

私人 DNS 为已启用或严格模式时，界面保留系统解析选项，不提示降级加密 DNS。

原生交付测试实测 Android 16 Resolver 成功回包在 Parcel 前缀后有制表符；按其实际格式核对零异常状态，再继续刷新设备当前活跃的解析缓存。未经确认仍标为未确认。

## 最终验收与产物

- 同源 ARM64：`WBD-Root-0.3089-arm64.apk`，包名 `org.wbdnext.rootclient.h3089dns`；
  产品源码 `57b97bbbbe53584e65d633fafec7ae837616efed`，
  SHA256 `8020e6d432200d845c72ccf22bf94bc15ee406dc5809817f7b4d7ad832558c96`。
  [构建](https://github.com/lly8666/wbd-next/actions/runs/50606314964)，原始 APK 单签名 v3 另行验证。
- [最终 Android 16 回执](../../evidence/M0/H3089-ANDROID-SYSTEM-DNS-ROOT.json) 与
  [工作流](https://github.com/lly8666/wbd-next/actions/runs/50606564992)：只广播 IPv6 DNS 的
  Wi-Fi 上，隧道（固定 6 档）、直连（Normal Off）、域名分流三组均完成系统和另一 App DNS、
  显式 UDP/TCP 及 AAAA 空答、普通 IPv4 TCP/UDP、无外部 IPv6 明文 DNS 查询、
  活跃系统缓存回执、Stop 撤销并再次用原物理 DNS。分流组保留 IPv6 外层 TCP 53。
  产品项目完成后，工作流在 stock 模拟器执行 `adb unroot` 时返回 `closed`，所以保留红色总状态和原回执。
- [缓存确认格式修正前的完整绿灯](https://github.com/lly8666/wbd-next/actions/runs/50605944087)
  已在 `38b96d087ee25de3fd894aa6dcfd5ccf730ae699` 完成同三种业务路径。没有实测 SIM2、
  真机 Root Manager 或 YouTube/ChatGPT；不宣称清除了 App 自有缓存或接管加密 DNS。
