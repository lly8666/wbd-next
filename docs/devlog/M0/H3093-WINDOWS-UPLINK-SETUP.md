# H3093 Windows 上游网卡配置工具

```feature-impact
{"kind":"updated","ids":["windows-uplink-setup"],"reason":"Add an opt-in Windows companion that selects a physical uplink, prepares and verifies an owned/borrowed Hyper-V host adapter, and can undo its own transaction. Do not change WBD transport or drivers."}
```

独立 Windows x64 桌面工具。选网卡后复用可核实的外部交换机，或创建允许管理
OS 共享的专用交换机。实际宿主 vEthernet 用管理网卡 MAC 与 OS 身份确认；只读
默认出口和可选字面服务器 IP 的最佳路由。不抢 WBD 自己的外层 /32、默认不改系统
优先级；若明确选择 Windows 首选出口，只改此虚拟接口的跃点。未启用 Hyper-V
或缺少驱动时显示对应前置项，不自动安装/重启。

UAC、在本机确认可能断网、先断开正在运行的 WBD。新建桥接只支持自动配置的网卡，
不猜已有桥接关系，不接管手工 IP/DNS/持久路由。专用交换机 ID 和更改的跃点先入
管理员事务记录；已有交换机不删除，第三方已改或新挂 VM/宿主管理口时拒绝覆盖。
本工具没有打开 XDP 重定向程序，单队列绑定/激活是无流量探针。

## 验收边界

Windows 2025 托管构建、Windows PowerShell 5.1 事务夹具和 WinForms 只读检查；
实体 AX200 的实际 Wi-Fi 桥接、WBD 认证后双向流量、休眠/重连和吞吐均尚未验证。
不在当前仅有 Realtek 的桌面或 GitHub Runner 管理口上创建外部交换机。

## 托管 Windows 构件

- 产品源码 `2cda6f544c2bc767a6505ca9a455b2257019174a`，[Actions 50638080132](https://github.com/lly8666/wbd-next/actions/runs/50638080132)；
  [原始归档](https://github.com/lly8666/wbd-next/actions/runs/50638080132/artifacts/17370861518)。
- 模拟事务 11/11，包含配置、重复运行、仅撤销本工具所有权范围、保留已有交换机及异常回滚；
  实际构建的 WinForms 通过只读界面/网卡枚举和探针非法索引验证。未运行真实 Hyper-V 切换，
  未绑定 AX200、不宣称实际 Wi-Fi 流量、连通率、吞吐或恢复速度。
- `WBD-Uplink-Setup-H3093-Windows-x64.zip`，101491 字节，SHA256
  `6066e72ed52bee5275c2996e5b7b21ec6ffd407a40a936e1d2660abd05a4d32d`。
  核验两件 x64 EXE 无 Authenticode；不含、不安装或启用任何驱动，继续要求现有官方 WinXDP。
