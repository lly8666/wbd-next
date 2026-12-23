# H3131：专用私网 TCP 默认启用

```feature-impact
{"kind":"updated","ids":["private-peer-tcp"],"reason":"Use the existing authorized private TCP host path by default on the dedicated native TUN topology; retire the Android checkbox; keep the ordinary Internet path, authentication and host firewall unchanged."}
```

- 将 H3130 的可选路径作为专用 10.66/10.67 私网默认。服务端仍须配置专用 `10.66.0.0/15` TUN 和 `10.66.0.0/16` 内合规租约池。原服务端 `/24` 或其它路由范围不变。服务器配置 `"private-peer-tcp": false` 和 Linux/Windows 客户端 CLI 的 `--private-peer-tcp=false` 仍可显式关闭。
- 客户端使用现有的服务端证书验证、认证签发的本机 /32。Windows 不覆盖已有 IP 分流，使用完整隧道；Android 使用 Root 路径，移除服务器设置的复选框，不再保存、转发旧键。IPv4 地址设置不变；客户端如果获得范围外的真正租约，缺省选项不阻碍其普通连接。
- 用户的系统防火墙、应用监听、转发策略仍生效，不新建公网或物理网卡入站许可。服务器原有专用 TUN 转发来源限制原样保留。无需新增线程、监听器、轮询或 per-flow 内存。普通 TCP 仍用原路径，只有常数级地址判断；私网 TCP 由标准 OS 栈处理，不叠加产品用户态 TCP 代理。未测吞吐或 CPU。
- CI 验收：Linux 两客户端原有六方向测试去掉显式互访开关；同源 Linux 服务器分别在隔离 WSL 与 Android 16 TAP 网络发起 HTTP，目标是准确的客户端 /32、独立应用 listener 和单次随机请求。Windows 原生 Wintun/WinXDP；Android 安装签名测试包，检查服务器设置，使用包内原生 Android/Root 引擎与普通应用 UID，避免将 AVD Root 夹具说成真实手机的 Root 管理器。不运行旁支模式或弱网实验。

### 首轮构建接线

- Linux 双客户端已实际通过：[51345360696 / Linux](https://github.com/lly8666/wbd-next/actions/runs/51345360696/job/158626889949)。不将同次运行未进入联网的 Windows/Android 记为通过。Windows 现调用原有 VS x64 环境后再编 WinXDP，Android 按原组装清单补上既有租约结构的两个精确 donor 补丁；不改报文、认证或 Rust 数据面。只在 crates/r0/Cargo 输入差异为空时，用同一 Linux 服务端二进制重跑剩余两端。

### 实连结果

- Linux [51345360696](https://github.com/lly8666/wbd-next/actions/runs/51345360696/job/158626889949)：6 个方向的 HTTP、UDP、ping 共 18/18；两个在线客户端分别取得 10.66、10.67，保留真实地址，停机清理通过。
- Windows [51347935660](https://github.com/lly8666/wbd-next/actions/runs/51347935660/job/158637880243)：WSL Linux 服务端主动访问 Windows 客户端 10.67.0.42:18080，正文和源地址匹配。默认主机规则下首试超时；仅在测试 Wintun 上按服务端地址和测试端口放行后通过。产品不安装这条例外，也不改变防火墙；正常断开和租约 /32 回收通过。
- Android [51348781571](https://github.com/lly8666/wbd-next/actions/runs/51348781571/job/158640558913)：Android 16 x86_64 官方 AOSP 模拟器，安装签名测试 APK，服务器页实际确认自定义 IPv4 保留、互访开关已删除。使用包内原生 Root 程序建链后，服务端主动请求普通应用监听的 10.67.0.42:18080，确认返回正文和源地址 10.67.0.1，正常停止通过。模拟器使用授权 ADB root 启动原生程序，不算物理手机或点击连接后 Root 管理器的测试。
- 三端未传互访开关；Windows、Android 共用经验证的 Linux 服务端二进制。运行之间没有修改 crates/r0/Cargo 数据面，只有 Android 原有租约拼装接线和 Actions/夹具。实际证据见 [结构化回执](/docs/evidence/M0/H3131-DEFAULT-PRIVATE-PEER-TCP-ACTIONS.json)。未测实际 CPU／吞吐及真机。
