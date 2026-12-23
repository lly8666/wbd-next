# H3128: Linux / Android 客户端固定隧道 IPv4

```feature-impact
{"kind":"updated","ids":["android-root-client","server-management-cli"],"reason":"Allow Android profiles and the Linux CLI to require an already authorized private IPv4 reservation; wire and data-plane validation stay unchanged."}
```

先用 H3127 的服务端预留功能给设备的账号与安装 ID 分配 IPv4 /32。然后：

- Android **服务器 → 固定隧道 IPv4** 填入预留值，例如 `10.67.0.42`，可随各连接配置保存。旧配置不含此项，等同留空。
- Linux 客户端加 `--expected-lease4 10.67.0.42`（可写 `/32`）；仍使用现有自动租约路径。
- 留空照旧使用任何服务器授权地址。填值只要求服务器给本次连接签发同一个地址；不向服务器发送新的租约请求字段，不用本机输入代替受保护的租约。服务器签发别的地址时，在安装该地址、读回或接管路由之前退出；Android 会提示检查预留或留空。旧的 /32 验证、内核读回、协议、访问策略与 Windows 原有设置不变。

专项 Actions 只跑纯 Go 地址输入与实际配置入口、有效租约不符时的安装前拒绝，以及 Android 生产源码编译、Android 配置保存/载入和原生 argv 检查。不会启动或运行隧道、设备或反向入站。此变更不提供新的实体 Android 或端到端网络验证。
