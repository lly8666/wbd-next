# H3304 用户要求简单收口：C4 Normal高档FEC默认，不叠加R2

2026-12-27 UTC. H3303中央产品 `68cefb9adee365724ce225c3807bdb0cbd433d24` 原先普通C3由Normal Off/Fixed/Auto及Game2 FEC选择性默认，C4质量档显式；用户明确优先低内重传、允许吞吐适当下降、不接受复杂新架构。最终两对现成R2构建的C4单独 vs C4+R2均真实完成：IPv4 retry8.040→5.210%, TCP261.14→255.28M, Win总CPU+3.56%/单位+5.93%；IPv6 retry5.889→7.228%, TCP168.45→173.35M, Win总CPU−14.82%/单位下降, 语音和Middle拒收反向劣化。物理2048，真实32+5零违规；额外R2未稳定改善质量，不选，不推广。详见组合报告。N1/N2均不进入中央产品；用户叫停复杂协议工作。

选择**仅C4自身在Win Normal Fixed/Auto cold default quality=ON，且有效质量逻辑仍只针对实际强FEC（repair strength≥16，当前高档），低档及Off普通C3行为不变**。原因是实际C4 180s两同机对照 Win总CPU−11.56/−15.69%、单位−1.29/+2.49%，TCP−10.46/−17.88%、全程真实逻辑retry12.859→1.076%、25.678→2.739%，末活跃0.14/0.18%，约65%活跃窗≤0.8%且连续40/51。尚非全程下行量级，短测一部分CPU+7–10%，故不宣称根治。Game2 FEC保持普通C3默认，Game4和Game Off显式策略仍非默认。物理环2048、额外20ms副本默认关、原manual优先；WBD_H3303_WIN_UPLINK_QUALITY=0可回退普通C3，WBD_H3303_WIN_UPLINK_ADAPTIVE=0观察不限制。冷选择没有新单包计算。此最终仅选择之前已测策略，不再开启新的业务性能实验；最终冷选择源码 `cadc07745e17a9992d65ed583d9c0c46a11f65bb`，正式[Windows Actions 52118628985](https://github.com/lly8666/wbd-next/actions/runs/52118628985)，22个H3303 exact native tests（含新cold selector）+2个既有Game regressions、Win release DLL、95个ABI实际闭合及GUI打包均PASS。只改变2个产品文件中old proven C4的cold selector，未重新宣称业务性能矩阵。

```feature-impact
{"kind":"updated","ids":["windows-uplink-adaptive-retx"],"reason":"根据用户质量优先及实际60/180s证据，选Normal高档FEC C4冷默认，退出未显示一致增益的R2组合；无新架构或协议。"}
```