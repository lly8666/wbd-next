# H3134：400 ms 往返加反向 ACK 假设的双端闭环验证

```feature-impact
{"kind":"updated","ids":["fec-fixed"],"reason":"An opt-in, short-block hybrid of the two existing repair schedules; qualify actual Linux client/server traffic and explicit ACK-loss assumptions. Keep default, wire, authentication and checksum rules unchanged."}
```

- 原附件只测下行，无法估计真实反向 ACK 丢失率。外层空 TCP ACK 与内层业务 ACK 不同，后者在隧道中不是可从外部可靠识别、可单独打标的明文分类。正常的累积确认可覆盖较早丢掉的 ACK；连丢、尾段、小窗口或同时缺失反馈才更可能产生明显影响。
- 三种反向假设：0% 空 ACK 丢包是控制；仅外层空 ACK 独立丢 5% 是工作假设，也不表示现实测得；反向所有已连接 TCP 段（含携业务的数据和控制）20% 成对缺失是压力场景，不以它推断真实 ACK 丢失率。下行各场景相同：20% 边际、相邻小于 25 µs 时按原模型 (\rho=0.973) 关联、最多两段。回执单列实际区分的空 ACK 与数据。
- 真实 Linux ARM64 Go 客户端和服务端，既有 Rust Fixed6 和 ISA-L，使用同一套产物。先从普通 ICMP 读回真实双向约 400 ms，再建链；受控丢包只在连接成功后由自有 relay 的两个 veth 入口施加。源端/接入端无外网默认路由，不触及用户设备。目标是由另一端的标准 TCP 服务持续发数据，客户端程序逐字节验证收到的数据。按本次实际发包的发送机会决定丢包，不把离线固定表硬当活跃 TCP 的时序。
- 同一台 runner 的固定 CPU 角色和每个方向条件不变，Original / First / Window / Hybrid 顺序以镜像 ABCDDCBA 跑。一个半程里的候选用同一随机种子；反向半程换第二个种子。各 ARM runner 的绝对速度不能直接互比；记录每台各腿实际计数和 TCP 时长。
- Hybrid（测试服务端显式 `WBD_FEC_IDLE_REPAIR_SPREAD=3`）对有恰好两条修复的短块采用已核的提前一条；三条以上满足原条件才使用有界窗口。有队列等待走原时限；默认不变，无协议字段、认证或校验改动。不能仅凭组件损失数字宣布实际吞吐提高。
