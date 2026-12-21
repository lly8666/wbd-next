# H3100 热点／USB 真实包路径诊断

```feature-impact
{"kind":"updated","ids":["android-root-tether"],"reason":"Add a separately identified Android qualification APK with an exact ICMP ingress/path witness that does not change sharing verdicts or tunnel configuration."}
```

0.3099 的一份私有 Android 16 真机诊断记录：一次自动、两次真正
旧顺序均读回规则与合成 FIB；关闭前两个方向和新 NAT 计数均为零。
用户另确认其他 FEC 模式也不通。日志没有证明哪台客机在本轮发出
IP 字面量请求，或哪层接收到。老分支在发 SYN 前准备手选活动接口的
硬件/eBPF 后备；0.3099 只在建链后恢复同一已选接口的老规则排序。
对真实手机来说，前置 FORWARD 顺序的模型不能解释三轮零计数的全貌。

本包是专用诊断，不是再次推测更换路径：
- 使用当前自动或手选转发代码。只在显示为 0.3100 热点诊断的
  独立包启用探针。内核包套接字只在已核实的 Wi-Fi/USB 共享接口
  及其实际桥接端口上，数发往用户测试端点 10.66.0.1 的 IPv4
  ICMP Echo Request，截取固定 IPv4 首部、不保留/导出地址、MAC 或
  任何载荷。使用源地址仅在本机做同一包目标的 FIB 查询。
- IPv4 raw PRE_ROUTING 与 mangle FORWARD 加四条无 target 的计数项；
  只匹配当前接管前缀到本次自有测试地址。它们不改变包的路径、mark
  或 verdict，不加入许可或拒绝，更不绕过 OEM 链。与接口撤销一并
  清理；崩溃场景的独立日志用于验证和恢复确切项，不清表。
- 可区分接管接口或桥成员实际收到、源地址不在选中网段、IPv4 入栈
  匹配实际入口、进到了内核 FORWARD 但出口不是 TUN、进入 WBD TUN
  上游规则之前的正常路径。合成 FIB 与真包不混淆。
- 维持原 DNS、被管客机 IPv6 限制、服务器外层 IPv6、协议、认证和
  FEC。普通 APK 和没有接管的其他网络无额外采样。

实际试用：停止旧包，启用热点并在诊断包选相同连接模式，使客机
重新执行一次 `ping 10.66.0.1`。随后停止 WBD，导出这份诊断。
必须读对应 0.3100 源，只有一次 probe 和一次导出；不需要为了这一
次再分别试自动/手动或改 DNS/FEC。
