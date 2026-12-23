# H3129 私网双客户端互访验证

```feature-impact
{"kind":"none","ids":[],"reason":"Add a source-locked isolated IPv4 application forwarding test only. No product or feature setting changed."}
```

- 测试产品固定为 `f7d5057ebf29fc2e1610d489a2f28c3eef25c2f0`；Windows、Android 和实体环境不在本次测试内。
- 复用 H1563 已验证的一台 Linux 服务器、两台独立 Linux 客户端拓扑。在隔离网络里核对两台客户端均已完成受保护建链，Linux 已装入对应 /32，两台仍在线。A 自动从 `10.66` 池分配，B 显式请求 `10.67.0.42`。
- 仅为这几个自有测试地址设置客户端 TUN 路由，服务器命名空间开启 IPv4 转发。之后分别跑各客户端到服务器、两客户端互访、服务器主动访问客户端三组正常 HTTP、UDP echo 和 ICMP；记录服务器 TUN 方向、客户端接收诊断、测试套接字结果和清理。
- 不修改产品、真实主机、防火墙边界或校验机制，不主动跑 FEC、弱网或 offload 资格。工作流初始化时状态为 NOT_RUN；以该次 Actions 原始回执为准，不能用配置/旧版结果代替。
- 首次 [51324787935](https://github.com/lly8666/wbd-next/actions/runs/51324787935) 在 Go 链接阶段缺 Linux Go 桥使用的现有测试 ABI 符号，网络步骤未运行。第二轮补齐仓库 Linux 构建原有的 ABI 编译特性，不运行其测试探针，不修改锁定产品。
- 第二次 [51325348204](https://github.com/lly8666/wbd-next/actions/runs/51325348204) 同源构建及两个业务会话 Ready 均通过，客户端内核读到自动 `10.66.250.170/32` 和申请 `10.67.0.42/32`。Python 测试探针变量遮住标准库模块，未发送应用测试请求；双方及服务端正常结束，命名空间与 TUN 均清理。本次是夹具失败，不是业务结果。

## 同源端到端结果

[Actions 51325881290 / job 158560505296](https://github.com/lly8666/wbd-next/actions/runs/51325881290/job/158560505296) 使用测试提交 `5dfc5c66a8685ed21639e51daf3b72bf4657dff3` 和上述固定产品。先核 TLS 认证、服务端同步有两个已就绪会话、客户端生成的 `10.66.61.174/32` 与 `10.67.0.42/32` 均在真实 Linux TUN 上。服务器命名空间 `ip_forward=1`；测试后双方仍在线。

| 方向 | HTTP/TCP | UDP 回显 | ICMP |
| --- | --- | --- | --- |
| A → 服务器、B → 服务器 | 通过 | 通过 | 通过 |
| A → B、B → A | 超时 | 通过 | 通过 |
| 服务器 → A、服务器 → B | 超时 | 通过 | 通过 |

原始 [artifact 17659128006](https://github.com/lly8666/wbd-next/actions/runs/51325881290/artifacts/17659128006)，`receipt.json` SHA-256 `7232760a79c68ce7925e1793946e1a7a7dee68e808543b9c7236a316bed3dada`。双向客户端 UDP 回显由目标客户端的应用收到并保留源地址，说明服务器 IPv4 转发可用。两方向 HTTP 源客户端 TUN 发出 SYN；服务端经自己的 TUN 发起该目标连接，两端都能按端口和序号对应到接收端的 `WBD_M0_TCP_RESET_NO_FLOW leg=middle`，目标本机 HTTP 没收到。结论：现有客户端新的入站 TCP 是本次互访不全的阻塞点，不是服务端总体转发未开启。测试按必须三种都通的门槛保留失败状态 `PEER_NOT_FULLY_REACHABLE`；同源构建通过、三个进程正常退出、所有自有 TUN 和命名空间清理通过。未验证实体网络及 Windows/Android；没修改产品。
