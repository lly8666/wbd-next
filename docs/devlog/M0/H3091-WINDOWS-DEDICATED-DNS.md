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
