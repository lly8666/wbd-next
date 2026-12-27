# H3303 Windows 单向上行重传、真实消纳压力、自适应与物理发送环最终收口

> 2026-12-27后续选择更新：用户明确质量优先并停止复杂架构，最后C4+R2额外收益不稳定。见 [H3304最终C4冷默认决定](H3304-C4-NORMAL-QUALITY-DEFAULT-DECISION.md)：Win Normal Fixed/Auto在实际强FEC≥16时默认走C4质量策略，显式QUALITY=0回普通C3；Game2 FEC保持普通C3，Game4/Off不额外默认。原下述C4显式选择是H3303 initial decision历史，已由仅Normal高FEC冷选择更新；R2/N1/N2不进入中央产品。

2026-12-27 UTC. 研发分支 `experiment/m0-h3303-win-uplink-adaptive`。原产品基线 `77d6522af5eaa78ecb18fa4fac893211680cc9c4`，最终选定产品源码 `9d442cbf5d58ac3107e46535bc1bf8507d8dec75`。中央集成仅复制十个实际产品源码 blob 与证据/功能卡，不复制试验夹具或 R1 小环 C++。H3304 会话级接收消纳反馈为下一项独立架构工作，本报告不将其算作已交付。

## 结论与默认策略

- Windows Normal Off/Fixed/Auto：默认启用 H3303 自适应新 TCP 数据准入。Off 及弱 FEC 必须同时满足实际本地压力、高重传条件才试探；健康时不设额度。Normal Fixed6/Auto 已有多组真实配对，重传及小业务质量有益。
- Windows Game2 Fixed FEC：默认启用，重复实测真实逻辑重传改善，平均绝对 Win CPU 不劣化。Game2/4 Off、Game4 FEC 的新机制均可显式 `WBD_H3303_WIN_UPLINK_ADAPTIVE=1`，但质量/吞吐成本未稳定达标，保持默认 OFF；`0` 为观察、不限速，未选模式 unset 保留原路径；失效的显式格式也不误启。原显式手动 wire/relay/sentinel 优先。
- C4 强 FEC 质量优先可另设 `WBD_H3303_WIN_UPLINK_QUALITY=1` 且 adaptive=1；目标健康≤0.8%，但实际全程尚未持续追平同负载历史下行，保留显式实验而非无条件默认。C3/C4 不增加逐包时间查询、锁、扫描或线程，不改变 RTO/BBR/FEC/认证或 20ms双发默认。
- R1 物理32槽 TX/completion/UMEM 不选；实际4对的收益不一致，出现大量真实 completion waits/credit-limited。产品保持2048槽，无小环实验代码。
- Linux 仅增加明确 cold Stop 的 `WBD_H3303_DIAG=1` 诊断，生产默认关闭。最终选择器由真正启动的 Windows owner 冷态传递 retry provenance 到新建 Middle flow；未启用模式、Local TCP、其他平台及 H3299原选择不被误激活。

## 分层根因，不能把 runner 当产品

H3303 首四个独立实业务臂（第一轮夹具解析错误中止不成配对，原业务与证据均保留）与后续正式配对已证明：

1. 正常 WinXDP 本地 published=completed 并不代表对端已收到或消费。跨 WSL 的真实 post-GE 差额与独立 veth tx_drop/wan0 rx_drop 及 softnet CPU drop 匹配，通常在数包误差内；veth两侧不得重复加。例：402036 缺口对402039 softnet，非FEC TX少发。FEC实际计划修复提交≥99.9916%（首四臂），候选到 Middle/TUN精确守恒。WSL softirq与产品TX owner固定核可重叠，整体平均CPU不能排除单核突发。实机物理Windows网卡/独立服务器 NOT_RUN。
2. 另有独立的真实WBD接收消纳问题。Normal 首IPv4在外层缺口极小（FEC source gap仅0.247%）时，Middle有103440/1047935拒收；这与H3271 early计数相等，物理硬满0，峰1011/1056。H3271是保护短流而提前拒绝已有≥8待处理包的同一TCP流；不能机械删除，否则以往硬满/短连接劣化。Game 的共享入口和实际发送noncopy亦有独立压力（Game4 Fixed可在WSL丢包近零时重传很高）。
3. 现有Middle每流BBR/接收窗、本机驱动完成credit不等于会话级远端入口/服务能力。H3303只用本机真实回执/逻辑重传做事后自适应（保持新DATA额度独立，ACK、UDP、控制、现有重传及FEC修复不被暂停）。强FEC C4用真实 generated TCP payload ratio及每秒三个有效样本的字节加权；generated与positive-copy分别报告，实际正拷first仍估成熟速率。无收益有界回撤，不设固定Mbps。

## 实际测试总览

31组同runner matched pair、62个业务臂，另四个真实独立首臂；所有最终配对实际TCP hash/EOF，实际Stop。统一单向UP、GE和真实RTT，H3299额外副本关闭、原双worker；清洁健康对照另列。详细每组 CPU、UDP/语音/短流、源/握手/Stop/阶段守恒及 artifact 在各报告。IPv4、IPv6和不同runner不强行配对分析。

| 试验 | run | 结论 |
|---|---|---|
| C1 Fixed | [52100111848](https://github.com/lly8666/wbd-next/actions/runs/52100111848) | 三个2流重传15.40→4.28%、5.71→4.77%、11.20→8.07%，TCP平/+20.8%/−1.8%；单流−31.9%过度收缩，触发C2成熟率修订。 |
| C1各模式 | [52100804601](https://github.com/lly8666/wbd-next/actions/runs/52100804601) | Auto、Game2Fixed有用；Game4Fixed吞吐−29.9%，其余Off本地独立压力为零，未触发。 |
| C2 Fixed/健康 | [52102034115](https://github.com/lly8666/wbd-next/actions/runs/52102034115) / [52102034231](https://github.com/lly8666/wbd-next/actions/runs/52102034231) | 4个受损对照真实重传下降，多组绝对CPU下降；单流仍有10.8–20.6%速度代价。真实unset→1清洁379→384M、重传0/0、UDP0损、Win单位CPU−0.55%，监测本身无显著成本。 |
| C3各模式 | [52102965223](https://github.com/lly8666/wbd-next/actions/runs/52102965223) | Auto25.34→4.70%、吞吐−7.2%、Win绝对CPU−13.4%；Game2Fixed25.59→5.62%、吞吐−9.7%、Win绝对CPU−6.6%；GameOff试探表现不稳；Game4Fixed12.46→5.88%但速度−32.4%与单位CPU+26.4%。 |
| R1真物理环32 | [52105466369](https://github.com/lly8666/wbd-next/actions/runs/52105466369) | 全部driver真实读回32/32/32并完成/归还；Normal两对23.90→11.60%、7.40→11.69%；Game4两对20.88→13.46%、32.53→40.83%。大量新增credit/wait，不能选。 |
| C4 quality 60s | [52106323764](https://github.com/lly8666/wbd-next/actions/runs/52106323764) | Normal三对全程4.86→2.41%、13.25→2.65%、24.17→3.61%，速度−0.8/+4.2/−4.4%；Game4 9.58→2.17%但速度−51.7%、单位CPU+76.9%。 |
| C4 quality 180s | [52107373649](https://github.com/lly8666/wbd-next/actions/runs/52107373649) | Normal v6 12.859→1.076%、TCP275.11→246.34M、Win总CPU−11.56%/单位−1.29%；v4 25.678→2.739%、TCP190.84→156.71M、Win总CPU−15.69%/单位+2.49%。活跃窗≤0.8%约65%，最长连续40/51窗，末活跃0.14/0.18%；整段未追平。 |

同负载历史 H3302 真实 W2Q Normal Fixed6 GE20/400ms two-flow DOWN 在242.72M为0.175228% (artifact17968891200)，另一组134.09M为0.28042% (17968980163)。Game4 Fixed6 DOWN 29.72M为0.063827% (17968307727)，另一组29.24M为0.045788% (17968184147)。不能把进步至几%称为下行量级；也不能把末活跃窗当全程。

## 版本和验收边界

C1 source `45a70cca7475dbcf1397faeff133d9adfcf42a66`, C2 `9b4192080fea36dda3d5b733523b1e57a431af5a`, C3 `f30d8436f2f1ed5b2b21c478d3840aa12a3e45a8`, R1 `7a610620d43022c925537779a2c0340eec190a58`（不进入产品）, C4 `25e0f565144b437e8302c27ae314c872442d8899`。最终 cold selector source `9d442cbf5d58ac3107e46535bc1bf8507d8dec75` 仅使选择机制及owner mark冷传递正确；最终 [Windows 52108111376](https://github.com/lly8666/wbd-next/actions/runs/52108111376) 21 H3303 native tests+2 Game regressions/真实release DLL/95直接GetProcAddress ABI/GUI包验证均PASS；[Linux x64 52108111383](https://github.com/lly8666/wbd-next/actions/runs/52108111383) 21 H3303 tests+正式二进制PASS。C1 Linux ARM64 build亦通过。实际性能证据来自上列显式0/1的已构建源码，最终仅冷selector传递，未宣称最终source再跑完整矩阵或物理设备验证。C4授予单调质量反馈、新DATA限制，Game4/Off未达到默认通过。H3304必需把接收真实服务速率/持续队列压力低频传回，不可拿邮箱槽数当400ms RTT的aggregate flight限额。此轮没有H3304 wire产品集成，也没有声明已解决这一架构缺口。

证据：
- `docs/devlog/M0/H3303-WINDOWS-FIXED6-UPLINK-RETRANSMIT-FORENSIC.md`
- `docs/devlog/M0/H3303-INITIAL-INDEPENDENT-UPLINK-FORENSICS.md`
- `docs/devlog/M0/H3303-WINDOWS-FIXED6-ADAPTIVE-PAIRED-RESULT.md`
- `docs/devlog/M0/H3303-C1-WINDOWS-ALL-MODE-ADAPTIVE-RESULT.md`
- `docs/devlog/M0/H3303-C2-FIXED6-MATURITY-AND-HEALTHY-RESULT.md`
- `docs/devlog/M0/H3303-C3-ALL-MODE-MATURITY-RESULT.md`
- `docs/devlog/M0/H3303-R1-PHYSICAL-WIN-TX-RING-RESULT.md`
- `docs/devlog/M0/H3303-C4-QUALITY-FIRST-60S-RESULT.md`
- `docs/devlog/M0/H3303-C4-QUALITY-FIRST-180S-STEADY-RESULT.md`

```feature-impact
{"kind":"updated","ids":["windows-uplink-adaptive-retx"],"reason":"Windows会话级以真实逻辑/复制重传反馈驱动的新增TCP准入，选择性默认、质量优先实验、Linux cold stage诊断；保留未达默认的Game及未选小环边界。"}
```
