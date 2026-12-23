# H3128: 三个客户端的地址分配模拟

```feature-impact
{"kind":"none","ids":[],"reason":"Extend the isolated multi-client configuration and lease regression; production behavior is unchanged."}
```

沿用三客户端、两个账号的组合，在同一实例的真实服务端租约分配器里并发检查：预留设备领 `10.67.0.42/32`；未预留的设备各领一个不同的 `10.66.0.0/16` 地址；另一账号即使本地要求同一个固定地址也不会拿到它，地址不符时在调用 OS 前终止。反向顺序重连时，继续使用原租约。

客户端参数解析、已有凭据与绑定检查、租约注册和安装前检查均使用当前项目的生产函数。该专项不启动真实客户端进程、服务端监听器或原生隧道，不是三端端到端连通测试。
