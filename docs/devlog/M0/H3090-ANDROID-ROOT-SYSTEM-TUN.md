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

旧版本基线：[Android 16 Game Off 6 组](https://github.com/lly8666/wbd-next/actions/runs/50612768610)。
签名 0.3089 同源 native、stock AOSP 36、自有混合服务器。新安装身份的 Game2/4 Off
均直接通过。固定档切回 Off 的一次同安装身份跑测收到 4 次
`POLICY_REJECTED`，自有服务器明确记为 `protected_epoch_reserve`；
旧会话释放后四车道及实际 App TCP/UDP、DNS 通过，未改变接纳策略。
它复现了相同的客户端失败分类，不证明用户服务器上就是同一个根因。
没有生产部署或真机服验证。

## 试用 APK 验收

- 产品源 `011c351c50e789f9a8a51352e7eff759bd855dba`，[双 ABI 构建](https://github.com/lly8666/wbd-next/actions/runs/50613265376)。
- [Android 16 签名界面与三组真业务复测](https://github.com/lly8666/wbd-next/actions/runs/50613362768)通过。
  签名 APK 安装后的首页/设置验收，既有全局 APP 对照，Root 系统模式外层 IPv4 和 IPv6；
  后两例 UID 0 与普通应用均完成 TCP/UDP。验证本机 DNS、默认 IPv6 拒绝、明确绑定路径
  仍在实体网络、Stop 清除；没有测试物理手机 Root 管理器或运营商网络。
- [ARM64 原签名 APK 构件](https://github.com/lly8666/wbd-next/actions/runs/50613265376/artifacts/17360986290)：
  `org.wbdnext.rootclient.h3090tun`，`0.3090-tun`，8,893,862 字节。
  APK SHA-256 `8585453dc1b943a6960245be786213fdfdeb4871f4a4f608c08543956fb56ee1`。
  原 v3 签名、二进制 Manifest、三件 ELF AArch64、源戳通过独立复核。

### 同一 0.3090 APK 的 Game 复测

[Android 16 六组](https://github.com/lly8666/wbd-next/actions/runs/50613948258)
和[回执](https://github.com/lly8666/wbd-next/actions/runs/50613948258/artifacts/17360783161)通过。
全局 APP 下新身份 Game2/4 Off 各约 1 秒 Ready，无受保护回复拒绝。
全系统 TUN 下同安装身份 Normal→Game4 Off→固定→Off；最后一段三次服务端
`protected_epoch_reserve` 后，未切参数或绕过接纳，既有重试约 9 秒完成四车道 Ready。
所涉六组均用真实应用完成 IPv4 TCP/UDP、普通 DNS 及 Stop 恢复。它仍不是用户服务器
或蜂窝真机上的复验；记录的时间不作为生产环境超时保证。
