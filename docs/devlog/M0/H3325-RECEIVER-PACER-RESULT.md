# H3325 会话级接收处理能力反馈 + 连续首次 DATA pacing

日期：2026-12-29 UTC。产品基线 `0906b377793b1505ccdb1668b4955e2dd7280a87`，H3319 本端FEC控制保持默认。H3321–H3323累计消费信用实验已完成20场严格业务验证，未采用。H3325仅实验。

```feature-impact
{"kind":"none","ids":[],"reason":"Archive H3325 receiver service feedback/continuous pacing actual evidence; no production runtime or default feature changes."}
```

## 设计依据与边界

参考成熟实现而不是复制其协议：
- [RFC9000 §4](https://www.rfc-editor.org/rfc/rfc9000.html#section-4) / [quic-go](https://quic-go.net/docs/quic/flowcontrol/)区分流及连接内存流控，窗口至少覆盖BDP，并提醒阻塞解除时突发问题。WBD已有每条Middle TCP的BBR、rwnd/cwnd与pacing；不再加一个跨流硬字节窗口。500Mbps×600ms=37.5MB逻辑在途，不应错误地用16MiB bank或一个几十ms储备限制RTT。
- [Aeron官方架构](https://github.com/aeron-io/aeron/wiki/Flow-and-Congestion-Control)使用真实消费位置+独立窗口，流控与网络拥塞控制分开；适合借鉴实际消费计数和轻量状态反馈，不照搬它的窗口/数据缓冲机制。
- [smux stream.go](https://github.com/xtaci/smux/blob/master/stream.go)累计消费与半窗口更新说明低频控制可降低开销；WBD的控制乘载在认证游戏外层，不能假定可靠字节流，故采用单调seq最新rate及活跃refresh，不依赖每一条控制喂给信用账户。
- [Flink网络架构](https://flink.apache.org/2019/06/05/a-deep-dive-into-flinks-network-stack/)为独立逻辑通道保留机会并借用共享缓冲；WBD已有每流TCP流控、入口fair、独立ACK/UDP/FEC调度，首轮不新增通道额度/每流扫描，必须验证真实短流与大流公平。
- [RFC9002 §7.7](https://www.rfc-editor.org/rfc/rfc9002.html#section-7.7)建议发送侧平滑节奏并限制瞬时突发、及时交付纯ACK；其所述有界漏桶与H3325连续虚拟时钟思路一致，但本项目仅添加独立的接收CPU首次DATA控制，不重写原TCP网络拥塞控制。
- [PIE RFC8033](https://www.rfc-editor.org/rfc/rfc8033.html)、[CoDel RFC8289](https://www.rfc-editor.org/rfc/rfc8289.html)提供低成本排队估计和区分持续/瞬时拥塞的思想。本项目当前mailbox无逐包入队时间戳，只能在低频既有锁内用队深÷服务速率估计排队延迟；这不是实测sojourn。

## 适配方案

把三类工作解耦：
1. 网络可用速度与RTT在途由既有Middle BBR/rwnd/cwnd/per-flow pacing管理。生成后的真实M4/EDT、ACK/重传/FIN/persist/FEC修复保持原样；不延迟已计入TCP scoreboard的数据。
2. 接收侧每40ms读取一次已有mailbox状态和实际Middle downstream消费（H3322 `Conn.after_read`，server origin socket接纳字节，client Local端点接纳字节；不把首个解密、FEC、重复、入口接纳、或最终应用层消费混为一谈）。仅持续真实接收压力激活会话级反馈，估计忙时实际消纳能力；清洁或稀疏业务不干预。反馈为认证kind0 q seq+rate的单调最新值，而不是可累加credit。变化立即发送，活跃期间有限刷新，旧/重复无效，stale释放。 
3. 发送端在Rust **真正首次DATA生成前**采用owner-scoped共享连续虚拟时钟pacer（GCRA近似连续速率，有限自然batch burst，rate变化保留实际剩余debt）；不用固定4ms票据、余额bank、每流扫描/全局锁、新队列或新线程。保留ACK/重传/FIN/Local CUBIC独立控制；TLP新DATA若受限仍可按既有语义尝试重传尾段。不按FEC档位或outer固定Mbps调速。健康时无限制，原有pacing/next deadline不变。

H3321实际首次DATA控制点+H3322真实消费计数是已验证组件；H3325仅替换控制律及时间组织，不把已失败H3323窗口作为产品默认，也不承诺高RTT或所有平台已经解决。

## 资格与决策

原生noqueue Linux ARM XDP Game2 F6 DOWN和x64 RAW Game2 F6 UP，双端独立4ms实际CFS额度，A-base仅校准，A/P同精确source；A真产品默认旗标0，P开启新实验。保持H3319各本端默认不变。正式35s两TCP、四低速UDP、直连UDP、ICMP；实际SHA/EOF/owned Stop、真实首发/消费/pacer活动、双端scope link/AF_PACKET、host每核CPU、真实M4、FEC planned/actual repair、真实外层字节CPU、short flow/flow间公平。只有在接收端确有压力且中间链路无观测丢包/主机未饱和时评价背压。若有明确收益且单位outer CPU未明显恶化，再用健康inactivity/no-cap及真实RTT/动态CPU容量复核；若无，不铺到Windows/其他模式，不改默认。

## H3325 实施与真实结果

Exact candidate `edd7375f2164ca55bb3e2730595ac8c2bc149fa0` combines continuous-generation core `4299767cfdb34cca9e8fa645acda078189b4e15f`, receiver/rate/authenticated control `792f939f1957d6a2312fa2c7818a8c403fcfcf43` and proven actual Middle consumption adapter. Linux x64/ARM64 clean no-probe [52446274267](https://github.com/lly8666/wbd-next/actions/runs/52446274267) both PASS; 43 previous +9 H3325 targeted per arch. P switches `WBD_H3325_FIRST_DATA_PACER=1`, `WBD_H3325_PEER_PACING=1`; baseline both0. Actual [52447433012](https://github.com/lly8666/wbd-next/actions/runs/52447433012), fixture `aa6cd4ba`, 6/6 strict. ARM A-base/P/A XDP DOWN, x64 A-base/A/P RAW UP. Four formal arms no observed scoped veth/AF_PACKET drops, host softnet drops or squeeze0, 5 UDP flows zero loss, M4 not_proven/no_same_turn=0; host per-core peak ARM38.1%, x6461.4%; two independent real quota caps .350/.257 and .55/.25 respectively (A-base uncap is calibration not causal comparison).

率＝内层重传字节/首次DATA字节，outer CPU＝正式实际WAN TX+RX GiB。

| 工况 | TCP A→P Mbps | 内层重传 A→P | Middle拒收 A→P | sender outer CPU s/GiB | receiver outer CPU s/GiB | short P99 ms |
|---|---:|---:|---:|---:|---:|---:|
| ARM XDP Game2 F6 DOWN | 88.437→77.744 (−12.09%) | 12.801→.315% | 36556→603 | 4.831→6.533 (+35.2%) | 3.670→5.064 (+38.0%) | 1046.9→1064.1 |
| x64 RAW Game2 F6 UP | 85.624→93.685 (+9.41%) | 6.122→.388% | 15761→957 | 8.567→9.191 (+7.28%) | 4.145→4.236 (+2.21%) | 38.19→17.44 |

- 真正新DATA与实际消费一致：ARM341934080B、x64412812288B。两发送端分别实际paced341034136B/411075308B；反馈真实copied/received=178/178和181/181，14B控制body加外层封装；无累计窗口、时钟额度bank。接收端实际rate从ARM5.44–11.22MB/s、x647.09–19.96MB/s自适应；10次真实cuts各，25/83 probes，端寿命idle release。发送端实际CPU ARM .33794→.33088，receiver .25676→.25647；x64 sender .51676→.54176、receiver .250→.24971。
- FEC主向真实copied/planned ARM484817/484894→345111/345131，x64422674/422718→413988/414048；MTU full group ARM85.82→93.56%，x6486.81→93.35%；反向实际repair兑现ARM94.26→98.59%、x6490.10→98.95%。没有靠砍修复提升质量。
- **严重多流不公**：ARM两长流A159.2/227.7MB→P334.37/5.76MB，弱流最大gap854.6ms；x64 A214.2/160.4MB→P376.90/32.97MB，弱流gap307.6ms。均无完整零秒，但大量吞吐集中于一条流，不能把aggregate吞吐理解为公平收益。真正GCRA blocked ARM866432，retry累计64.79s/最大291us；x64432202，26.27s/最大880us。累计retry是多个回调的累加，**不是墙钟停顿**；大量重复尝试和长期流垄断说明当前只共用rate、未公平分配实际发送机会。
- 结论：接收实际消费能力反馈有效抑制Middle入口丢包，且FEC满组/真实兑现改善。但同一会话的首次发送必须有公平、可借用的机会；继续调receiver速率或窗口不能解决先到大流独占。H3325不默认，下一项仅改sender公平等待与重复试探，receiver保持exact。保留两端真实结果，不把单个x64吞吐提升作为产品胜利。

[6场完整收据](../../evidence/M0/H3325-RECEIVER-PACER-ACTUAL.json)。
