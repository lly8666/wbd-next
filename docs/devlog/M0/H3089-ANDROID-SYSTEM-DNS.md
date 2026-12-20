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
