# H3128: 从固定地址切回自动的两种情况

```feature-impact
{"kind":"none","ids":[],"reason":"Add configuration-only tests for removing a fixed IPv4 expectation and switching a manual request to automatic; product behavior is unchanged."}
```

- Android/Linux：清空期望并未清除按安装 ID 的服务端预留；同一身份仍得到 `10.67.0.42/32`。重新载入撤除该预留的服务器配置后，同一安装从 `10.66.0.0/16` 获得 IPv4 /32。
- Windows 原有模式：账号拥有手动 `10.67.0.42/32`，同时服务器启用 `10.66.0.0/16` 池，且没有设备自动预留时，同一账号从手动请求转换为自动请求，会直接从池内分配。

验证生产选择和分配函数，不启动三端客户端或监听器，不验证真实断开、热重载或端到端连接。
