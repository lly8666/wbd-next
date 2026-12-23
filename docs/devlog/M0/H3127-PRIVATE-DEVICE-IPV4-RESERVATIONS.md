# H3127: 私网设备 IPv4 预留

```feature-impact
{"kind":"updated","ids":["server-management-cli"],"reason":"Optional private IPv4 reservation for an authenticated installation through the existing lease reply; no wire, authorization, firewall or transport changes."}
```

Linux 服务端新增可选 `auto-client-reservations`。它只在已有自动分配时、按已认证账号和现有安装 ID 为指定设备返回固定私网 IPv4 /32。IPv4 仍通过原有的受保护租约回复下发，没有增加协议字段，也没有给客户端选择未经服务端预留的地址。未配置此项时行为不变。

在现有 `server.json` 中合并如下字段（账号必须已经存在；安装 ID 例子是占位值）：

```json
{
  "tun-ipv4": "10.66.0.1/15",
  "lease-pool": "10.66.128.0/17",
  "auto-client-reservations": [
    {
      "username": "device-account",
      "installation-id": "01000000000000000000000000000000",
      "lease4": "10.67.0.42/32"
    }
  ]
}
```

- 自动池仍落在 `10.66.0.0/16`，10.67 段可用于授权预留。例子保留服务端 `10.66.0.1`；若要整个 10.66 /16 做自动池，可用 H3126 所述的另一网关配置。
- 安装 ID 是客户端在现有自动租约模式使用的设备标识，不是账号密码。Windows 可用既有的「安装 ID」，Linux 使用原 `--installation-id-file` 的设备标识；Android 使用应用自身已有的安装标识。未新增 Android 手动 IP 表单或导出设备标识功能。
- 只有账号与安装 ID 都一致的现有自动客户端才拿预留地址。同一账号的另一台未预留设备仍从自动池领址。预留地址不能与旧 `manual-client-leases`、动态池、另一条预留、网关或子网保留地址相撞。旧 Windows 手动配置继续走原入口；改用服务端预留时，Windows「隧道 IPv4」留空走自动。
- Windows、Linux 和 Android 继续使用现有自动租约回复，不需新增客户端协议或另发客户端。未做三平台端到端连接验收。
- 本变更只做地址分配，不改对端授权、物理网卡、防火墙、TLS、完整性或收发状态机。新入站 TCP、跨客户端 UDP/ICMP 和不同平台的本机监听均不是此次上线或已验能力。

## 验证

使用项目固定的原 Go 源 `a7a82db31fe736ffedee330795a3234d358f1984` 和 Go 1.23.12，在隔离云环境装配当前产品层改动。Linux 产品配置包的五项定向测试及 16 个子用例通过，覆盖受预留设备、同账号的未预留设备、另一个账号、服务端地址/自动池/旧手动地址重叠拒绝，以及既有默认和手动配置。真实管理 JSON 入口至原 CLI parser，以及直接 CLI 参数，得出同一策略。链接用的是此前核对哈希的 H3112 Linux x64 原生库；这些测试没有调用原生数据面或启动隧道，不能当作同源新包或跨平台/真机验收。

另用新构建的实际 Go 服务端 CLI 执行三份合成 `config check`：有效预留通过解析，随后云环境拒绝读取接口的 Netlink 调用；地址撞动态池、账户不在名册两份被配置解析按预期直接拒绝。没有产生可交付的同源服务器包，没有改系统状态。

独立 Actions 检查只运行普通地址配置、Go 租约分配单元和 Linux 管理 CLI 的合成 `config check`。不启动 WBD 服务、TUN 或客户端，不运行端到端网络/接收校验用例。
