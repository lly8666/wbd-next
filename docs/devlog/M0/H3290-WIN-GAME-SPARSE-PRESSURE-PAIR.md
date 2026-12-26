# H3290 Windows Game Fixed 稀疏压力保护：唯一同包同机实测

## 结论
H3289 source-cap 已消除已读取但无法实际FEC提交的静默损失；H3290候选只做已有source room内有实际压力时的有限高频UDP前seal舍弃。Game2 Fixed6 small-strict D0→D1同机一对，voice50/100正向与回声均零业务丢包，成功样本P99约257/260→161/162ms，真实100ms deadline miss 10.57→2.45%；TCP26.38→29.39Mbps，highpps/bulk UDP损失仍低于0.052%，实际前seal shed518。候选实际激活，未新增queue/固定限速/每包probe；carry优先代码本轮 promoted=0，仅high-shed实际证实。

本对同时有直接underlay P99 36.30→20.24ms、D0 generator sustained70%不合格而D1合格，虽然总offer差仍<7%，所以不能把全部延迟/吞吐改善唯一归因H3290。建议保留窄scope opt-in（当前默认OFF），如选择默认，仅能基于这一个Game2 Fixed6 small-strict压力工况评估。Game4/Off/Normal没有做H3290业务证据，不冒称覆盖或反复重试。原H3289容量纠错有独立真实同机严重loss→0证据。

## 源码、构建、唯一测试
- 产品 `51e3ab547e3fea1f6b7dcab56b9557bbdbf001c6` parent H3289 `4ab9f4b86efd85d7e97e73bee52caf8fea141868`，tree `c3b703ee0b91dc61a7baba95d15a906319ef852b`。
- selector `WBD_H3290_WIN_GAME_SPARSE_PRESSURE=1` 且 actual small-strict + actual Game FEC；0/unset/false/off、flow-fair、Off、Normal旧路径。16固定严格IPv4 UDP tuple，原turn monotonic ms，首次截断不资格，两完整100ms窗各≥100读帧判高频，1..30判低频；pressure内已确认低频sticky。真实 positive constrained overflow连续3次近期证据，零cap不读也不晋级；实际排空或full credit清proof。每turn同一原capture BATCH、≤4个严格已读高频bulk shed，需近期已确认稀疏需求；保留未知/fragment/DNS/控制及原carry、更不重试已尝试FEC源。稀疏carry仅原已读slot、原settle/真实seat、每24实际work最多一次，preserve FIFO。
- 4 exact blobs：
  - `crates/wbd-engine/src/v4_ingress_fair.rs` e5c5b78f9b459463fe049603ac386df5dd26ee0d
  - `crates/wbd-engine/src/v4_windows_game_native_runtime.rs` 4224aa3273bf9414f7b5f4900b57eeda7a3b7f70
  - `crates/wbd-engine/src/v4_windows_game_sparse_pressure.rs` 2f94c14c9718477537f35bf7103107c5370afae8
  - `crates/wbd-engine/src/v4_windows_rust_tcp.rs` f8916b9616a813cae135c617f05a4978b8c67f8c
- [Native build 51980242268](https://github.com/lly8666/wbd-next/actions/runs/51980242268) SUCCESS, job160714793989：H3289实际no-probe 2/2 + H3290 no-probe 3/3 (selector、两窗/sticky、zero source cap/MAX4/unknown/fragment/work credit)，release DLL + original Go + signed drivers、95 direct GetProcAddress，GUI468 PASS。artifact17924013822，`WBD-Windows-x64-H3290GameSparse.zip` 实际13,559,616B SHA256 `fbe7124cce4a551a5d14628c1dad856c1c32c15aca19fffb989ca8f9985f4674`。
- [唯一真实 pair 51981098247](https://github.com/lly8666/wbd-next/actions/runs/51981098247) SUCCESS1/1、job160717497877；fixture `e92b9fc2d1c4fab5f9fa2649915c0e3bad488083`；artifact17924597963 SHA256 `7694f8021f2f0fc534d1541b0856026d2a8a2b040c26af2b677390196df2c02f`，本地校验和/ZIP integrity verified。cap-only0→cap+sparse1，两个Windows完全同一个正式候选ZIP，Linux peer固定旧 `3f55da5a1a6f9b73e65ae6e6cf38f9aefeec72f1`，未混入D或RX batch。精确mixed-source guards正反离线测试，实际两臂全硬门通过，不重试。
- 75s压力 + 15s idle + 10s recovery；4无限TCP、12kpps同尺寸128B UDP、2kpps 1152B UDP、高优50/100pps 128B真实echo、同真实outer IPv6 path 5pps direct；WinXDP与Linux L4实际认证和copy receipts。每端产品pin一个core，Win/WSL不能声称物理独立，禁止跨OS one-way clock。

## 同一 runner 实际数据
| 指标 | D0 cap-only | D1 cap+sparse |
|---|---:|---:|
| four TCP exact hash/EOF | PASS | PASS |
| TCP Mbps | 26.38296 | 29.38760 |
| 50pps accepted/forward/echo | 3713/3713/3713 | 3750/3750/3750 |
| 100pps accepted/forward/echo | 7361/7361/7361 | 7490/7490/7490 |
| voice forward/echo missing | 0/11074 | 0/11240 |
| generator missing（非产品包丢失） | 176/11250 | 10/11250 |
| 50pps RTT P50/P95/P99 ms | 45.775/128.734/257.209 | 35.339/79.280/160.754 |
| 100pps RTT P50/P95/P99 ms | 45.927/127.070/260.008 | 35.485/79.744/161.725 |
| accepted声包含实际未达deadline：50ms | 4378/11074 (39.53%) | 2214/11240 (19.70%) |
| 100ms | 1171/11074 (10.57%) | 275/11240 (2.45%) |
| 150ms | 398/11074 (3.59%) | 148/11240 (1.32%) |
| receiver max gap 50/100pps ms | 164.705/158.731 | 75.194/65.519 |
| direct received/echo | 375/375 | 375/375 |
| direct P99/max ms | 36.296/78.326 | 20.239/25.407 |
| highpps small accepted/lost | 846272/99 (0.0117%) | 883840/451 (0.0510%) |
| bulk accepted/lost | 142912/2 (0.0014%) | 148336/72 (0.0485%) |
| origin socket drops | 0 | 0 |
| generator sustained70% requirements | both false | both true |
| delivered GiB | 0.484448 | 0.520721 |
| Win pressure process %core | 41.09 | 45.32 |
| Win pressure pinned core % | 94.18 | 93.01 |
| Linux pressure process %core | 97.75 | 98.69 |
| Linux pressure pinned core % | 98.61 | 99.61 |
| Win whole100s process core equiv | 0.3279 | 0.3636 |
| Linux whole100s process core equiv | 0.7695 | 0.7773 |
| Win CPU s/GiB | 67.86 | 70.01 |
| Linux CPU s/GiB | 159.25 | 149.68 |
| old Source scans/drop/deferrals | 15140/55/15085 | 14312/518/14296 |
| D1 qualified/high/low/shed-room/shed-overflow/promoted/untracked | disabled | 138/3/3/502/16/0/0 |
| source cap turns/zero | 58456/47526 | 47138/36762 |
| invalid_frame/offer/arena/owner/submit/source_not_ready | all 0 | all 0 |
| FEC source accepted/repair copied | 1233179/1471829 | 1295957/1593160 |
| Win XDP published==complete | 5418411 | 5787459 |
| Linux wan0 RX | 5418120 | 5787083 |
| Linux Game raw | 5408330 | 5776651 |
| RX invalid/stale | 140/473 | 124/544 |
| TUN product delivered | 1004047 | 1046767 |
| TUN netdev RX delta | 1004003 | 1046722 |
| softnet drop/squeeze | 0/427 | 0/313 |
| qdisc drop | 0 | 0 |
| Linux L4 pub==complete pending0 | 453555 | 489167 |

两臂 actual product receipt 源51e3、Linux3f55、fixturee92b、`PASS_ACTUAL_WINDOWS_LINUX_NATIVE_game2-fec`、`PASS_TRUE_TLS_RUST_WINTUN_WINXDP_OS_WAL`、`PASS_BOTH_OWNED`，原CLI、actual inner MTU1338、1 W1Q/1 L4，均绿色。D1 actual 518前seal confirmed high UDP drop 与两个应用流总523缺强吻合，非逐包证明；voice均0缺。Recovery voice50/100 D0=500/999全部forward/echo、D1同，未出现额外业务丢失。D0/1 direct路径与生成供给有真实差异，且promoted0，因此应清晰区分实测效果、算法因果与未证scope。

## 选择
保留H3289真实容量安全修复，不为延迟退回不可见source拒绝。H3290实证低损失、较低尾延迟、有限高频bulk代价，具方向价值；默认OFF直到专业选择。没有真实证据证明对所有Game4或未限速一般家用场景普适，不新增其他测试/重跑。
