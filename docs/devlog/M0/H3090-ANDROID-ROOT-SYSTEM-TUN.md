# H3090 Android 首页与 Root 全系统 TUN

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Move capture scope to Settings, hide the Device VPN preview, and install an owned Root TUN policy for ordinary device-default traffic without changing carrier admission."}
```

- 首页连接、断开保持同一主按钮位置，服务器操作同宽同高；不再显示接管范围快捷键。
- 设置中可选全局 APP、仅选定 APP 或全系统 TUN。旧 Android VPN 预览选项隐藏；
  其存量配置恢复原先的 APP 选择，不自动扩大权限。
- 全系统 TUN 为本机默认 IPv4 走原有独立 TUN；显式绑定网络、受系统保护的套接字、
  Android 本地策略、热点转发及 WBD 自己的 IPv6 外层不被改成走该 TUN。
  系统默认可路由 IPv6 被拒绝，原有普通应用 IPv6 边界不变。
  规则与现有 Root 所有权、安装核验、Stop 和故障恢复一同管理。
- 私人 DNS 不降级；DNS 按原先所选托管策略或跟随系统。未更改 tcplike/tlslike、
  TLS、认证或 FEC。诊断增加最近 Game 启动的有界模式和阶段摘要。

## Game Off 现场与对照

现场 TXT 显示失败轮已完成外层连接与 TLS，3 次保护回复被分类为
`POLICY_REJECTED`，未到租约/TUN 接管；随后 Game4 固定档、Normal Auto 都 Ready。
第一轮的模式行被导出尾部截断；Game Off 来自现场操作描述。
拒绝分类本身不揭示服务端的具体拒绝原因。不绕过它，也不把失败模式暗中换成固定 FEC。

旧版本回放：[Android Game Off 基线](https://github.com/lly8666/wbd-next/actions/runs/50612342118)。
仅使用同源签名 APK 和自有混合服务器；不是用户生产服务器。
