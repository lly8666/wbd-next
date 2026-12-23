# H3129: 显式申请私网 IPv4

```feature-impact
{"kind":"updated","ids":["android-root-client","server-management-cli","tls-auth-multiclient","windows-portable"],"reason":"Distinguish automatic and explicit 10.67 IPv4 lease intent using the protected application request; preserve TLS, reply and data-plane behavior."}
```

- Android 在服务器设置填写固定 IPv4，Linux 用 `--request-lease4`，Windows 在原隧道 IPv4 项填写 `10.67.x.x` 即发起申请；留空从服务端的动态池分配。原 Linux `--expected-lease4` 仍只核对。
- 两段地址建议显式配置 `tun-ipv4: 10.67.0.1/15`、`lease-pool: 10.66.0.0/16`。已认证的 10.67 请求须在 TUN 范围、避开本机及网段保留地址与服务端保留项，且不能占用别人的租约。
- 同一安装在新的冷会话里可从固定转自动；同一在线会话换代不改地址。分配处的同一锁保证冲突拒绝后原租约不变。
- 新字段只在 TLS 内申请中，回复格式、TLS 握手、密钥派生和数据面未改。客户端与服务端须配套升级，不兼容旧申请格式。
- 专项只覆盖配置、声明编解码以及地址选择/占用/切换，不启动原生端到端业务。没有开启客户端互通；现有 TCP 客户端不能直接接收新的独立入站流，不能仅凭服务端能找地址就宣称互通。
