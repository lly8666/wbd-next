# H3352 — 原生 TCP 跨流公平服务推广

2026-12-30 UTC. 用户授权推广 H3351 已证明的 Game 公平修复到所有平台/模式/档位/上下行，包括 RAW 和 WinDivert。Exact tested source 9d2a60e6da70b15156b9e996a901c7413bcb8666.

```feature-impact
{"kind":"updated","ids":["fec-fixed","fec-auto","game-fixed-fec"],"reason":"Select shared native TCP fair-ready service for existing Normal/Game, Linux server and Linux/Android/Windows client including RAW and WinDivert. No new FEC mode or protocol. Scoped real functional evidence and mixed-quality outcomes in devlog."}
```

## 范围及实现
只3个 Rust 文件。Linux Normal server实际epoll ready batch使用persistent last-served flow RR，覆盖root、shard和共同native入口。H3351 Game既有独立RR原样保留。客户端所有平台共同 ClientOwner 实际 readiness 是现有 flow deadlines；按现有到期顺序保存未服务后缀，最多256个flow ID可复用分块、每次实际tick前revalidate真实deadline，沿用32 flow/64 output额度。无每包扫描、新线程/数据队列、定时器、驱动、FEC、BBR/cwnd、ACK、RTO 改动。WinXDP/WinDivert NativeTcp共同入口，Linux L4/RAW、Android RAW Normal/Game共同入口。默认 unset/1 ON，WBD_H3352_FAIR_TURNS=0还原H3351（既有Game服务端RR仍生效）。所有Normal Off/Fixed0–6/Auto及Game2/4 Off/Fixed覆盖；仅代表性实际工况验证非全档全笛卡尔。Main未动。

## Exact production build
Linux x64/ARM64 run52740640802 no-probe artifact18237536142/18237820014; Android x64/ARM64 run52740640806 artifact18236137619/18236857323; Windows x64 run52740640761 artifact18235853708. Five builds PASS, native manifests/hashes, Windows signed official drivers and ABI/GUI check. 两项H3352新单测通过。

## 实际：39组同机A/B、78臂、624条TCP全部精确SHA/EOF/Stop，开关与运行回执验证。
- [Linux clean 12对](https://github.com/lly8666/wbd-next/actions/runs/52740640802) + [Auto/GE20 5对](https://github.com/lly8666/wbd-next/actions/runs/52742046726)：34/34真实，32/34严格（原28/34严格，Auto4臂错误沿用Fixed增强ON期望，实际正确Auto disabled/extra0，离线纠正；另外1臂owned AF_PACKET7226、1臂cgroup observer）。所有272流每正式秒均有交付，short8/8。NormalOff XDP UP751.53→777.88M Jain.9906→.9949 outerCPU19.35→18.87；Fixed6 RAW UP258.49→257.86M Jain.9411→.9776 CPU22.47→22.58；NormalOff RAW DOWN396.35→427.38M Jain.9799→.8543（最弱比.684→.385，无零秒，最大gap14.3→13.8ms，CPU34.64→32.62）；Auto RAW UP348.22→348.07M Jain.99389→.98171；Auto XDP DOWN411.55→418.12M Jain.97638→.99912；Game2F6 RAW UP短P99427→24.7ms；G4Off RAW DOWN短P991081→52ms。GE20 G2F6 RAW DOWN Jain.99699→.99967、业务95.58→94.09M、CPU/actual outer GiB23.96→25.94(+8.25%)；G4F6 RAW UP Jain.98332→.99423、TCP43.54→43.43M、最大gap455→808ms、短1342→1120ms、CPU基本平。无笼统全优声明。
- [Android RAW实际10对](https://github.com/lly8666/wbd-next/actions/runs/52741640824)：API36 AVD，同机160/160流精确；所有formal CPU windows measured，cores peak100，非物理手持设备。7/10 Jain改善，3/10轻微下降、吞吐约±4%。Normal Auto DOWN Jain.95765→.97789,127.76→130.27M；Game2 Off DOWN .98684→.99894,74.82→72.22M；G2F6 DOWN .97964→.99437,65.48→62.91M。G2F6 UP A/B同时全流零交付，具体A2s,B4–6s，echo5504→5193/6000；原始记录两臂RAW socket真卡死outq230400 !POLLOUT/EAGAIN约2s，A lane1 reopen1/B3，不能归因单流RR；残存RAW问题不修改。Normal F6 UP ping/P99负样本保留。
- [Windows WinXDP/WinDivert真实12对](https://github.com/lly8666/wbd-next/actions/runs/52742046845)：Windows native Wintun↔WSL2 Linux IPv6 outer，192/192实际流精确，24/24 selector匹配；B客户端183124轮/67702竞争轮，A全0，Linux Game既有RR保留。全部24臂有global WSL softnet time_squeeze，个别核心/实际drop，所以0/12无干扰严格对，性能仅观察。mean Jain .917→.927（6/12提高），总业务−4.45%、每对吞吐变化中位−1.48%、outer CPU/GiB中位+0.95%，voice echo missing712→586，Ping581→580/720，流秒零交付4→2，all8 active718→718/720s。XDP F6 UP Jain.548→.759、弱流18.49→28.65M（总450.69→418.87M，path drop/CPU flags）；Auto UP .780→.859，弱流16.95→20.27M；XDP NormalOff DOWN Jain.838→.677、总417.03→342.43M、弱13.63→11.37M，始终每秒positive，非等质scope；XDP G2/G4 F6 DOWN基本Jain1、低延时；Divert G4Off DOWN Jain.982→.997、echo445→218，Ping14→20，仍高延迟；Divert G2F6 UP echo3→30/9000、Ping21→12/60，G4F6 echo255→336/9000，Jain略降，残存WinDivert质量问题未解决，不宣称无副作用。Windows短事务原始ZIP保留，本报告未独立提取。实际 outer CPU denominator scoped unique physical outer TCP443 byte counters（非driver TX、业务或TX+RX）；Linux Game DOWN若无plan分母不推算repair fulfillment。

## Decision
依用户明确要求三平台所有现有模式默认推广真实ready公平轮转；功能/路径验证完整，性能不承诺全模式必然改善；保留可回退0。未改 H3351 原Game server RR、BBR、FEC、deadline、driver、low-water或pressure机制。无物理NIC/handset/public WAN证明。负样本与scope如上，不另开重复矩阵。

Evidence: [Linux](../../evidence/M0/H3352-LINUX-COMPACT.json), [Android](../../evidence/M0/H3352-ANDROID-COMPACT.json), [Windows](../../evidence/M0/H3352-WINDOWS-COMPACT.json). 原始实际artifact/immutable log blob、scope与每流记录均索引。

Catalog maintenance: feature entries are compacted to the repository's 16KiB card limit, preserving historical records, evidence and scope. Runtime source unchanged.
