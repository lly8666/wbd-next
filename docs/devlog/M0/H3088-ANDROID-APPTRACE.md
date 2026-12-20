# H3088 Android App 联网记录

此 APK 只添加诊断入口。现有隧道 Go/Rust 原件固定在 H3085
0dcc8b0b4e0957bff367bed831cd64d398d15d7a，打包逐字节核验；无协议、服务端、
认证、FEC、DNS 策略或 IPv6 规则变更。不需要使用 Android 系统 VPN。

```feature-impact
{"kind":"updated","ids":["android-app-trace"],"reason":"Add manual, timer-limited per-App Root diagnostics and ZIP export in a separate Android test build without changing the underlying WBD traffic."}
```

## 使用

安装独立包 0.3088-apptrace，与原包共存。先在旧包断开，再在测试包导入原有配置，
重新允许该包 Root。保持发生故障时的真实网络、DNS 与传输模式，不要先清缓存或改 FEC。

在设置 → 诊断与恢复 → 开始 App 联网记录，可选择 YouTube、ChatGPT，也可把 Chrome
选作对照。等显示记录中，回到原生 App 点开视频或做一次 ChatGPT 请求。不必改设置，
可在同一窗口用 Chrome 打开同个视频对照。复现后回 WBD 停止，或等两分钟自动停止，
点击分享记录 ZIP 或保存记录 ZIP。请私下传 ZIP，并说明当时选了哪张 SIM / Wi-Fi；
SIM 卡号、登录信息和媒体/对话内容不写入。默认不录，平时无诊断抓包或采样。

## 判断顺序

1. 对齐人工时间、物理网络和 WBD 代际；看 App UID 有无费时的系统 DNS 查询/空答。
2. 若 DNS 结束较快，比较实际 TCP/UDP 的首个包/首个负载与秒级流量。
   只有 UDP/443 重试、然后切 TCP 才有回包，支持 UDP/QUIC 路径假说，不能只凭端口证明 QUIC。
3. 如果有 TCP 建连且首个返回负载早、持续速率慢，区分单流与隧道原生统计是否一起停滞。
   需要根据客户端证据决定要不要对照服务端出口；单边 ZIP 不能断言是运营商、服务器还是 CDN。

## 观测边界

- 按选定 UID、IPv4 五元组和短时 socket 观察窗口归档。抓取仅在 WBD 自有 TUN 上，内核
  对包只留下 IP/固定传输头，文件只存时序与字节数，不保存包体或解密。应用直连、立刻被
  IPv6 路由拒绝、存在时间太短或无法可靠归属的连接并不一定有 TUN 记录。
- Android 的 AOSP 系统解析日志有查询 UID、网络和耗时，但会隐藏部分域名/应答地址，缓存
  命中与 App 自带加密 DNS 可能无记录。不改系统日志持久属性，也不试图恢复被系统隐藏的字段。
  TCP/UDP 能观测的真实目的 IP、端口不会再遮盖。
- Root 权限、厂商 SELinux 或内核限制导致探针不可用时，ZIP 会明确标出其缺口。
  原生隧道计数属于整个会话，不是某个 App 的单独 FEC 丢包计数。


## 验收记录

- [ARM64/x86_64 APK](https://github.com/lly8666/wbd-next/actions/runs/50596094505)，UI/记录器源码
  `092e4a6c35e226076919f312755c08e6cfe05a70`；签名检查及 H3085 原生模块字节对照通过。
- [真实 Linux 内核 TUN](https://github.com/lly8666/wbd-next/actions/runs/50596623990)：同一选定 UID
  的延迟 UDP 实际得到回包、另一路无回包；另一个 UID 有实际流量但没有相应归档数据。
- Android 正常的数毫秒探测可能在两次 socket 采样之间完成，首轮 stock AVD 已出现这种
  覆盖边界。会用实际延迟的同一自有端点单独验收，不能用首轮入口通过冒充 App 逐流通过。

- [Android 16 完整诊断入口与真实 TUN 观察](https://github.com/lly8666/wbd-next/actions/runs/50597077775)：
  签名 APK 实装后，用界面选择普通 App、开启、停止并验证实际 ZIP 内容。该组独立自有 WBD
  会话的观测器使用同包所带原生可执行文件，在实际 WBD TUN 上按控制 App 的 UID 精确匹配。
  UDP 47/1232 B 的首回负载分别在 592/622 ms，TCP 6,553 B 在 628 ms 首回并收到完整字节；
  UDP 1200 B 出站可见，窗口内入站 0 B。观察套接字自身没有丢包。整轮 CI 的原业务全通过
  断言因此保持红色，不把一次无回包写成全链路都正常。
- [前一轮实际 WBD 原生观察](https://github.com/lly8666/wbd-next/actions/runs/50596850101)：
  同一个签名包的原生观察器记录到 UDP 47/1200/1232 B 和 TCP 全回，DNS、Stop 通过；
  那一轮的 UI 脚本没选中预指定夹具 App，不作为 ZIP 验收。
- 上述都不是实机运营商、真实 YouTube/ChatGPT、Root Manager 或产品修复验收；还需用户现场 ZIP。
