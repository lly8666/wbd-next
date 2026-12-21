# H3100 真实包取证的对照

```feature-impact
{"kind":"none","ids":[],"reason":"Add kernel and Android tests of the exact signed packet-witness candidate; no additional product change."}
```

Linux 用真实私有接口和连接，在同样 FIB 命中 TUN 的条件下比对：
正常时能看到 AF_PACKET、raw 入栈和 mangle 转发；已有 raw 拒绝时
仍能定位 AF_PACKET 与 raw 到达但没有 FORWARD。确保见证不改变
原有拒绝，且清理仅撤自身。Android 16 首先验证同源签名包的普通
Wi-Fi/外层 IPv6 流，然后复用上轮共享顺序试验：FIB/早期 FORWARD
可看到而较晚 OEM 模拟链仍阻断，手选后业务和诊断应同时工作。
Android 下游仍是自有夹具，不声称复现这台手机或其厂商驱动。
