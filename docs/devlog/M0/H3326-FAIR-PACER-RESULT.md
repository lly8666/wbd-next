# H3326 实际竞争流公平发送机会与首次DATA重复试探修复

日期：2026-12-29 UTC；继续 [H3325](H3325-RECEIVER-PACER-RESULT.md)，产品基线 `0906b377793b1505ccdb1668b4955e2dd7280a87`。**本轮不选择对端pacer作为默认，不改中央生产源码。**

```feature-impact
{"kind":"none","ids":[],"reason":"Archive experimental sender fairness/cached first-DATA pacing actual evidence; no production runtime or default feature changes."}
```

## 只修已证实问题

H3325真实首发+接收消费完全对齐，内重传和接收拒收下降>90%但共享pacer先到先得，两长流被热流严重垄断，真实blocked调用高达86.6万/43.2万。这不是修改receiver速率控制可以解决的问题。借鉴Flink逻辑通道隔离、现有WBD原公平调度，加入仅实际争用的ID等待轮转，无竞争时仍借用全部会话pacing能力。候选 `0d0f3a74df44fb4e951856e8c0345147afe2cffa` parent exact H3325 `edd7375f2164ca55bb3e2730595ac8c2bc149fa0`；仅修改 `pktkit/vtcp/conn.rs`、`linux_owner.rs`。Receiver/wire/速率控制/FEC/H3319/default均原样。

- owner内仅在真实首次DATA竞争时注册稳定ID，intrusive FIFO链和O(1)HashMap操作，不保存任何packet/data，不扫描实际TCP连接集合；自然可发送burst quantum完成或遇下一次真实pacing block则旋转，单流/无等待者借用全部；无sendable data/自身TCP cwnd/window/pacing限制主动撤销等待，经真实eligible+8ms的head lease保证遗弃队首不能无限HOL。
- 首次DATA无可发送机会时缓存实际retry deadline/速率epoch；避免热ACK带来的重复GCRA除法、segment options和尝试。速率改变使缓存失效，原native_resume/现有timer驱动，最多5ms重新检查速率；ACK、retx、TLP尾重传、FIN、persist、Local和M4真实提交语义不改。owner通过Option<Box<state>>在原TLS scope转移状态，不复制大状态或逐scope分配。
- 原H3325 9项+H3326新增4项（固定热流先回调的2/8流公平和aggregate速率约束、单流借用/稀疏短流、队首过期取消/释放、缓存和速率释放），加原43项，Linux dualarch clean no-probe [52448741933](https://github.com/lly8666/wbd-next/actions/runs/52448741933) 56/56 per arch PASS。
- 实际 [52449845501](https://github.com/lly8666/wbd-next/actions/runs/52449845501)，fixture `6833d42c`，同H3325 test contract A-base/P/A ARM XDP DOWN、A-base/A/P x64 RAW UP，Game2 F6，清洁原生4veth/noqueue、真双进程4ms CPU cap .35/.25 和 .55/.25，A flags0 product、P两个H3325 flags1；H3319本端三项均默认1。6/6 strict actual PASS。A-base仅校准，四正式臂全部scope veth/AF_PACKET零drop、host softnet dropped/time_squeeze均0、host max core busy ARM38.68%/x6450.52%、五路UDP零失，Ping90/90，各主/反向真实M4 no_same_turn/not_proven零，Long TCP exact SHA/EOF/Stop，无长流零交付秒。

## 同机正式 A/P

比率＝内层重传字节/首次DATA字节（旧sent总计口径分别ARM2.984→.144%、x6412.553→.851%，不混用）。双端outer CPU s/GiB＝各自正式WAN TX+RX字节。

| 工况 | TCP A→P Mbps | 内重传 A→P | Middle拒收 A→P | sender outer CPU s/GiB | receiver outer CPU s/GiB | short P99 ms |
|---|---:|---:|---:|---:|---:|---:|
| ARM XDP DOWN | 56.398→44.292 (−21.46%) | 3.076→.145% | 5300→51 | 8.412→11.712 (+39.2%) | 6.404→8.399 (+31.2%) | 58.61→24.95 |
| x64 RAW UP | 106.915→109.711 (+2.61%) | 14.355→.858% | 50843→2933 | 5.199→6.725 (+29.3%) | 2.917→3.597 (+23.3%) | 1030.13→11.72 |

- **公平竞争确实发生**：ARM流A150.98/95.76MB→P97.09/96.69MB，弱/强min/max .634→.996、最大gap103.73→28.67ms；x64 A221.18/246.57MB→P191.52/288.47MB，min/max .897→.664、最大gap264.15→51.61ms，仍有不均但未出现H3325单流几乎垄断（不同runner不能直接计算跨版本因果改善）。P两端的fair_turns ARM118312/x64169896，waiter_peak均3，fair_blocked110742/135865，cached_deferrals166047/259156，expired_heads6/0，cancelled_waiters1688/1177。实际blocked239527/350007、累计各请求retry41.89/44.34s（不是墙钟停顿）、最大369/535us。不是仅单测通过或模型模拟。
- **实际消费及反馈真实闭环**：ARM sender总首发195919872B=receiver after_read，实际paced195286632B；x64482935808B=receiver after_read，实际paced481547530B。两边peer control copied/received分别178/178、181/181。接收反馈rate范围ARM3.93–6.50MB/s、x645.32–18.24MB/s，9/20 cuts、28/85 probes。无硬累计bank/窗口、无假消费。
- **FEC无牺牲**：ARM主向planned/math/copied269570/269546/269546→203950/203950/203950，MTU full82.26→85.83%；x64598150/598150/598148→486043/486043/486041，full83.08→94.64%。反向实际修复兑现ARM90.20→97.89%、x6492.55→99.24%。Ping P99 ARM27.2→16.3ms、x6419.5→11.5ms。
- **效率代价仍明确**：ARM sender/receiver实际核 .32765/.24941→.34735/.24912，useful CPU s/GiB 47.61/36.24→63.96/45.87；x64 .44618/.25029→.46735/.25，useful34.49/19.35→35.22/18.84。单位百万外层包CPU ARM8.420/6.410→11.070/7.939，x645.777/3.241→7.374/3.945，因此不只byte分母/减少重复流量造成。此为整体实际成本，不把全部成本增加臆断归给HashMap或任意单一函数。ARM未达到吞吐、CPU要求。

## 结论与收口

H3325/6共12/12真实严格臂，研究成熟架构后的方案实现了真实处理能力反馈、受控首次新数据生成、真实FEC修复和多流公平的基本功能，确有明显质量收益。H3325与H3326的差异是针对已证实流饥饿修复，**不是不存在副作用或已解决所有受限CPU/RTT/平台**。当前按每个首次DATA回调进行共享会话pacing、等待/重试的实现即使加入缓存，依然未达到单位外层处理成本及弱ARM吞吐要求。因此不继续试探速率/每档阈值，不默认、未启动Windows或高RTT实验。H3319原本端FEC协调仍为产品选择。

若后续继续，应该改变实际工作调度粒度：在owner原服务轮/实际FEC source batch边界预留可借用的公平工作时间，复用已有TCP逐流节奏，把接收压力变成低频owner调度权重而非每个DATA回调重新参加共享节拍；必须证明不产生已生成数据积压/伪重传、不增加FEC欠额，并同时保持满组、短流与真实CPU效率。不因一个复杂实验成功而重复建设整套单流流控。Windows Game可以共享同一Rust core及已有认证控制路径，但本轮该算法效率未通过，Normal/Android和Win不应机械迁移。

[全部6臂真实机器证据](../../evidence/M0/H3326-FAIR-PACER-ACTUAL.json)，原Actions完整artifact保留业务、CPU quota、真实M4、FEC及链路日志。
