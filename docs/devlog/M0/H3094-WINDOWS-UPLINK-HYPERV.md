# H3094 配置工具按需启用最小 Hyper-V 环境

```feature-impact
{"kind":"updated","ids":["windows-uplink-setup"],"reason":"Support user-approved enablement of the minimum inbox Hyper-V components from the existing Windows x64 uplink configurator. No driver install, forced restart, connection protocol, DNS or WBD data-plane changes."}
```

点击「配置所选网卡」后先检查本地 Windows。现有 Hyper-V 可用时不安装。支持的
Windows 10/11 客户端若缺组件，显示待安装项；本机管理员同意后由 Windows DISM
启用缺项加必要依赖。明确请求的组件限于 Hyper-V hypervisor、服务和 PowerShell
管理模块。不请求 Hyper-V Manager、VMConnect、WSL、Sandbox、Windows Hypervisor
Platform 或 Virtual Machine Platform。官方组件在系统组件库或 Windows 当前配置
的服务源内获取，不改变 Windows Update 策略，不绕过家庭版、固件、BCD 或签名限制。

如果 Windows 要求重启，保存所选物理网卡 GUID（不记服务器 IP 或路由偏好），不创建
交换机、不自动重启、不注册后台启动任务。重启后重开工具，按原确认走网络配置。
撤销仍只处理工具创建的交换机与记下的跃点，不卸载系统组件。没有 Hyper-V 的 Windows
Server 不由此程序启用；已有正常 Hyper-V 的 Server 可使用原网络配置逻辑。

文档：[Microsoft Hyper-V 安装](https://learn.microsoft.com/windows-server/virtualization/hyper-v/get-started/install-hyper-v)、
[Microsoft 硬件要求](https://learn.microsoft.com/windows-server/virtualization/hyper-v/host-hardware-requirements)、
[Windows DISM 启用选件与依赖](https://learn.microsoft.com/en-us/powershell/module/dism/enable-windowsoptionalfeature)。

## 验收边界

CI 使用 Windows 5.1 模拟组件启用事务，覆盖 Home、无虚拟化、已有、仅补缺项、
待重启、失败、记住网卡与不改路由；另外读取 hosted Windows 的真实 DISM 清单和
命令参数，不在 Runner 或现场电脑启用 Hyper-V。实际 Windows 客户端安装、重启
后可创建外部交换机，以及目标 AX200 的双向业务，需要试用机验收。
