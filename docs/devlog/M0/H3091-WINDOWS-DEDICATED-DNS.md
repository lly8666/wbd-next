# H3091 Windows 原生明文 DNS 入口

```feature-impact
{"kind":"updated","ids":["dns-split-ipv6"],"reason":"Clarify native Windows DNS scope and journal at most four explicitly configured dedicated IPv4 DNS endpoints on Wintun; leave IPv6 capture and physical bootstrap unchanged."}
```

源基线为集成分支 `ea56fe42b`。Win 原有 IPv6 /1、物理 WinXDP（包括
原有 IPv6 外层）和 Rust DNS 分发保留。没有增加驱动、WFP、全局 DNS 或
IPv6 开关，也没有修改建链、认证、FEC 或普通业务逐包热路径。

- 默认不添加额外规则。选定中国域名分流时按原 QNAME 策略选择直连或隧道；
  未启用时，进入 Wintun 的明文 DNS 按原单一隧道 DNS 处理。保留本地 AAAA
  空答，不修改加密 DNS 或既有 Windows 名称解析策略。
- `dns.capture4` 是可选的额外**专用 IPv4 DNS 主机**，最多四项；只加本次
  Wintun 的精确 /32。禁止产品外层服务器、租约、主 DNS 重复、系统本机 IP
  与现有网关，不扫描网卡 DNS，不更改其它程序的路由。同一 IP 的非 53 流量
  也会改选 Wintun，只应填写不承载其他用途的专用解析器。
- 使用同一个 WAL/Stop/CAS；就绪前用真实 Windows 最优接口核对新增地址，
  这些规则不能接管明确绑定物理网卡的 socket。默认 IPv6 /1 不覆盖已有
  更具体 / 链路本地路径。本轮不将 IPv6 启动解析改用 IPv6 DNS。
- WinGUI 修正旧开关说明：native 需要一个 IPv4 隧道 DNS。旧 `dns-hijack=false`
  不能作为安卓式的“跟随系统”；直接给出可理解的配置错误，而不是进入建链。


目录登记和验收复用 0dcc 的 Linux 自有对端；本次 Windows 构件独立绑定精确源，
不能把 WSL 测试当作物理多网卡覆盖，也不能把未验证的系统解析写成全部接管。

## 2026-12-20 同包验收

- Windows 产品 `677e795510e91f4d76f7972696860127c55d0932`，
  [原始构件 17365154796](https://github.com/lly8666/wbd-next/actions/runs/50624529274/artifacts/17365154796)，
  便携 ZIP SHA256 `32ee622e911aa58bf90495ef35a70420762ff62892053f020ba0e6c8cb6442f1`。
  Windows Go、原生 DLL 和 GUI 457 项自测通过；Wintun/WinXDP 驱动签名验证通过，WBD 产品程序未签名。
- [外层 IPv4 Normal 对照](https://github.com/lly8666/wbd-next/actions/runs/50626064527)：
  同包和未改的 Linux 对端，默认组指定探针一直命中物理答复，未新增 /32；
  开启组 TCP/UDP 53 连接前后命中物理、连接中只命中隧道端，/32 随 Stop 消失。
  [外层 IPv6 Auto](https://github.com/lly8666/wbd-next/actions/runs/50625628190/job/156212807744)
  同包得到相同 DNS 结果；普通默认 IPv6 TCP/UDP 连接前后到达自有对端，连接中对端均收到 0 个。
  三组均通过普通 IPv4 TCP/UDP 双向、系统 DNS 查询命中 Wintun、受管 AAAA 无上游空答及 Stop 恢复。
- [初轮](https://github.com/lly8666/wbd-next/actions/runs/50625034811)的 IPv4 Normal 首次 TCP DNS 超时不忽略；
  [次轮](https://github.com/lly8666/wbd-next/actions/runs/50625628190/job/156212808157)先卡在已有单边 UDP 探针早退，
  没有进入 DNS。复用双边都达条件才退出的夹具后，IPv4 的新旧配置两组才完整通过。
  仍未覆盖首包时延、用户实机或多物理网卡；并未实施全系统加密 DNS、显式物理网卡绑定或更具体 IPv6 路由接管。
