# H3316 — Windows WinXDP / WinDivert all-grade real FEC repair audit

User request: test all Normal/Game Fixed FEC grades under unrestricted sustained business, including WinXDP, not just maximum-grade WinDivert. **Audit only, no change to selected production defaults and no new transport candidate.** Product baseline exact `367c3d2dced685db0ff49c5c634b80ba9884dba0` (H3310B); H3312B/H3314/H3315 remain unselected. Exact measurement-only source `f4c3c243dcf3db69056d7bebb64dd4e5cecb61a4` parent 367c: two files only, one Windows Game successfully returned math-row accumulator, owned Stop reads existing Fec2Owner per-class counters and final M4 receipts. No algorithm, TTL, scheduling, locking, timer, queue, rate cap, profile, protocol, driver or default selector change; no probe features. Windows Normal unchanged. Actual [native build 52314091460](https://github.com/lly8666/wbd-next/actions/runs/52314091460), artifact 18058143310, GUI477, ABI closure/pinned stock driver, exact portable package SHA256 ee8f3c2c70679da900847e3bdd7312757ddd46f17330cc657ad2c616deeb7441. This is measurement build, not a promotion or user release.

## Evidence / method

Fixed0..6 means 16+2/4/6/8/12/16/20 for full groups; partial group repair uses round-up configured ratio. Normal Auto is separate; Game Auto unsupported. IPv6 outer MTU 1460; two unrestricted TCP flows plus 100pps small/large UDP & 50/100pps voice; 35s formal business, 5s pre/post, flow-fair, two Windows native workers, WSL2 Linux x64 peer exact 485a7ee3f6d3c3f3b6e5fb13a97a1f7b134f486b bundle from run52224407970. Clean or GE20 RTT400ms outer-only TCP443 filter with bypass direct control; no fixed wire/application throttle. Both drivers selected explicitly and run on same hosted Windows-2025 runner in alternating order when both arms available. Real business payload hash/EOF, native owned Stop, grade/profile activation, per-core CPU and source cadence readbacks. Low-grade GE20 sometimes stalls TCP and is not a peak-capacity sample; clean offers separately test high load. Hosted WSL/CPU jitter and high CPU samples confound strict equal-throughput comparisons; do not conceal them or extrapolate physical AX200/USB.

[Clean UP 52315556426](https://github.com/lly8666/wbd-next/actions/runs/52315556426), [GE20 UP 52315556300](https://github.com/lly8666/wbd-next/actions/runs/52315556300): 22 paired configurations each; 44 jobs, 88 planned arms. Many low-grade formal jobs red solely because legacy post-business observer expected profile=6 even though both real authenticated grades, payloads and Stop passed. Independent CRC verified raw artifacts and actual profile logs are authoritative; do not rerun already valid arms to change observer color. Three original clean arms absent due application gate PermissionError (N F1 XDP) / WSL image revocation server offline (G2 F6 pair, strict cert checking retained); GE20 Auto Divert was not run after XDP auxiliary voice helper PermissionError although the XDP TCP and FEC receipts/Stop completed. Sole [supplement 52318600071](https://github.com/lly8666/wbd-next/actions/runs/52318600071) 3/3 SUCCESS, four missing arms only (clean N F1 XDP 18059738349, clean G2 F6 pair 18059278033, GE20 N Auto Divert 18058414245); fixed post-observer grade assertion per actual configuration, bounded same-gate transient read retry, unchanged product. Final UP: **88/88 actual TCP SHA/EOF, owned Stop and FEC ledger; 87 complete helper quality receipts** (GE20 Auto XDP voice helper incomplete; additionally G2 F5 Divert GE20 sustained UDP offer qualification false, so that arm is not fully qualified for UDP quality). Supplemental single arms are not same-host performance comparisons with earlier arms. No additional re-run.

Exact plan = existing source owner r_planned on actual closed groups including pressure-cancelled closed jobs. Owner fallback pressure_sources is separately counted and not inferred from nominal k. Game generation actual successful math quantum row count, offer only accepted adapter row, copied = timely first positive M4 logical-row credit while tracked flight live (not physical lane-copy count or peer receipt), finalized sent=sum of classes. **All valid Game records sent=copied<=offered=generated<=planned, class closed/full/partial/k_hist matches, zero pressure_sources/jobs**. Normal old H3066 planned/generated/driver_copied exact; no independent offer field, NA. Original WinXDP Game parity_offered/copied only had accepted-offer denominator; H3316 corrects that claim, not runtime. Game peer unique received repair denominator absent; authentic systematic/recovered candidates and late complete repair recognition diagnostics are not equivalent to unique parity receipt, and late recognition can exceed sender timely logical credit. WinXDP TX bytes absent in driver logs, thus CPU/outerGiB NA, not estimate. WinDivert actual L3 TX/RX bytes; both have actual packet counts. CPU sampling ~45s vs generation totals covering setup/teardown, approx normalized, not strictly time-aligned.

## Results and decision

All Normal Fixed0–6 + Auto clean plan=gen=copy 100%; GE20 minimum 99.9697% Fixed5 Divert; Auto XDP actual all100%, Divert 99.9903%. No material sustained generation shortage shown. Low grade GE20 business only ~5–31Mb/s for F0–2, not capacity proof; genuine clean sustained N F1 XDP 410.91Mbps demonstrates high load.

| Fixed grade | Clean Game2 XDP / Divert copied/plan % | GE20 Game2 XDP / Divert % | Clean Game4 XDP / Divert % | GE20 Game4 XDP / Divert % |
|---|---:|---:|---:|---:|
|0|99.98 / 83.11|99.92 / 98.69|99.89 / 64.51|99.92 / 48.15|
|1|99.69 / 86.90|99.99 / 94.18|98.93 / 40.12|99.72 / 33.00|
|2|100.00 / 73.67|98.35 / 83.40|99.75 / 25.56|99.84 / 39.51|
|3|99.40 / 45.60|97.87 / 77.52|98.99 / 20.06|99.63 / 25.96|
|4|99.81 / 33.72|86.96 / 59.89|97.38 / 17.69|97.52 / 21.31|
|5|99.84 / 41.24|97.80 / 52.40|98.00 / 8.61|93.88 / 19.77|
|6|99.04 / 21.71|99.39 / 57.79|95.68 / 11.68|93.74 / 10.95|

Game2 shortage is predominantly never-generated rows; generated=offered=copied for every valid pair; no missing rows simply from driver rejection. For example clean G2 F6 Divert 472485 planned→102559 generated/copied, class pressure=0, MTU-source full groups 96.239%, expired flights19197 vs XDP599; therefore group fill is not root cause. GE20 XDP G2 F4 actual shortage 455736→396294 copied (86.96%), expiry class jobs5389; isolated host evidence not a universal grade-specific causal claim. WinXDP Game4 F5/F6 GE20 93.88/93.74% and clean F6 95.68%; modest but real deficiency.

Game4 Divert two distinct deficits. Clean generated/plan grades0..6 82.26/88.89/65.49/47.00/35.30/26.88/22.39%; GE20 88.02/88.67/72.02/53.34/39.82/31.14/25.56%; GE20 copied/generated 54.71/37.21/54.86/48.67/53.52/63.48/42.84%. GE20 F6 317559→81168 math/offer→34771 timely copied: 236391 not generated and 46397 generated not credited. Divert SendEx uncertainty=0; no evidence that driver API rejected all those rows. Already generated rows may be delayed by physical first-copy service/flight expiry; some late peer recognition can arrive after active flight retirement. Serious deficiency occurs even in samples with host core sampled peak <95% and TX worker <85% (GE20 F0/F4/F6 host peak94.8/94.6/93.8%, TX83.1/78.6/80.4%, directP99~15/16/14ms). Not simply overloaded runner or grouping. WinDivert Game4 clean small/bulk/voice100 missing F0..6: 32/35/27,102/140/72,50/93/51,129/220/127,68/127/56,120/236/101,84/162/83; XDP all zero except F1 small/bulk each2. Voice100 P99 XDP28–45ms, Divert224–915ms. GE20 F6 Divert small/bulk452/512 vs XDP0/0; voice50 P99 829 vs507ms. Clean G2 F6 accepted UDP/voice no missing, but Divert generator missed voice50 9/voice100 37, voiceP99 ~676–696ms vs25–26ms XDP. Direct control valid clean loss0. Higher XDP speed may saturate Linux Middle, so low Divert TCP retransmission is not quality proof. Game4 strict inner retry receipt absent, NA.

Cost: on clean G4 actual packet CPU XDP5.85–9.17 vs Divert18.15–29.90s/Mpkt, GE20 G4 ~2.75–3.45x XDP unit packet CPU. CPU/business throughput is not outer-unit efficiency. Report all available outer counts below. **Conclusion:** retain Normal unchanged; WinDivert Game repair issue applies to all fixed grades, even 0. Game2 first focus actual row scheduling/generation and preserve source protection; Game4 also timely true M4 first-copy capacity/service. WinXDP Game under high pressure shows smaller but meaningful missed repairs; audit evidence, not authorization to change its runtime. No default promotion (H3315 remains separate candidate), no further scheduler experiment in this task.

## Raw UP ledger / exact artifacts

Each line: mode grade artifact ID, XDP then Divert, each `source/plan/gen/offer/copied; TCP Mbps; sampled Windows CPU seconds`. Normal source=source_copied, Game source=source_offered. Unique parity peer receive NA for Game. All raw evidence in specified run. N F1 XDP and G2 F6 pair are supplemental artifacts; original invalid G2 F6 artifact18059126257 is retained, no business.

```text
N F0 18058157825 2150811/272157/272157/NA/272157;630.35;29.41 | 959631/123226/123226/NA/123226;277.50;36.67
N F1 18058586911 1409887/354654/354654/NA/354654;410.914;29.328 (supplement 18059738349) | 594291/150675/150675/NA/150675;168.85;36.95
N F2 18058118548 2195772/825908/825908/NA/825908;644.42;30.56 | 838695/317024/317024/NA/317024;241.28;37.14
N F3 18058157795 1924646/963550/963550/NA/963550;564.01;29.17 | 854118/428285/428285/NA/428285;246.19;37.97
N F4 18059451427 1288332/968643/968643/NA/968643;375.44;29.75 | 406563/307437/307437/NA/307437;112.90;37.86
N F5 18059910424 1584681/1584681/1584681/NA/1584681;463.30;28.81 | 695925/695925/695925/NA/695925;199.14;37.45
N F6 18057293755 1252046/1567295/1567295/NA/1567295;363.83;24.11 | 680809/852971/852971/NA/852971;194.57;37.08
N Auto5 18057553441 1724316/1724316/1724316/NA/1724316;504.48;30.66 | 704806/704806/704806/NA/704806;201.83;39.08
G2 F0 18059641688 983807/130752/130728/130728/130728;233.53;29.20 | 357464/50439/41921/41921/41921;96.72;36.05
G2 F1 18059780669 871300/224501/223815/223815/223815;205.98;25.81 | 448330/116922/101604/101604/101604;122.71;38.06
G2 F2 18058532750 1737233/656232/656200/656200/656200;405.11;28.91 | 679157/258983/190788/190788/190788;190.32;37.78
G2 F3 18058962703 772558/390726/388380/388380/388380;184.97;28.53 | 329412/167474/76365/76365/76365;88.44;39.03
G2 F4 18059372474 1134712/855269/853675/853675/853675;265.80;29.81 | 489469/370339/124893/124893/124893;135.18;37.09
G2 F5 18057264275 997841/997841/996271/996271/996271;239.26;29.69 | 651251/651251/268550/268550/268550;181.62;36.84
G2 F6 18059278033 (supplement) 533486/673592/667139/667139/667139;127.962;29.953 | 374261/472485/102559/102559/102559;101.225;37.484
G4 F0 18059601381 588157/81596/81530/81530/81504;139.61;30.70 | 210417/32098/26403/26403/20706;49.43;31.81
G4 F1 18058019517 529971/138838/138061/138061/137359;125.21;26.95 | 294112/77697/69063/69063/31169;70.04;37.56
G4 F2 18059616542 792586/304744/304008/304008/303979;189.98;30.27 | 357672/138108/90452/90452/35296;88.82;40.09
G4 F3 18059277124 442077/225194/223248/223248/222909;104.69;28.88 | 222581/113699/53439/53439/22811;49.40;39.00
G4 F4 18058718029 406770/309303/301672/301672/301210;95.04;28.05 | 232035/176839/62420/62420/31286;54.40;40.44
G4 F5 18059781144 597068/597068/585175/585175/585150;146.28;29.27 | 346241/346241/93081/93081/29796;82.32;38.81
G4 F6 18058852370 343681/436527/417882/417882/417664;81.62;29.50 | 218332/277187/62057/62057/32378;48.99;42.05
```

Original clean Normal F0..6/Auto peer accepted XDP vs Divert: 272157/123226,354654/150675,825885/317024,963550/428285,968502/307437,1584244/695925,1567004/852971,1724316/704806. G2 late_complete_repair_skips XDP/Divert F0..6 =130728/41921,223814/101604,656200/190788,388380/76365,853675/124893,996271/268550,667139/102559; demonstrates actual receiver recognition, not typed unique-repair denominator.

Clean outer metrics same order. Each arm `TX packets/RX packets/TX bytes/RX bytes/CPU s per million TX+RX packets/CPU s per TX+RX GiB`; XDP TX bytes and GiB NA. N F1 XDP supplemental, G2 F6 supplemental both.

```text
N F0 2429816/168986/NA/29859827/11.32/NA | 1087535/144955/1557906070/23709415/29.75/24.90
N F1 1770425/127399/NA/23593158/15.45/NA | 749541/99835/1066313875/17304819/43.51/36.62
N F2 3029531/213285/NA/39172918/9.42/NA | 1160477/177670/1662726504/30632509/27.76/23.55
N F3 2896115/213447/NA/40105311/9.38/NA | 1287174/159357/1847608088/28271232/26.25/21.73
N F4 2263241/177891/NA/35469830/12.19/NA | 718585/153440/1015648339/28905602/43.42/38.92
N F5 3177751/263322/NA/52420089/8.37/NA | 1396557/206408/2003449579/38821876/23.36/19.69
N F6 2828353/278629/NA/57103406/7.76/NA | 1538530/261681/2204662853/49128731/20.60/17.66
N Auto 3455656/270692/NA/53114043/8.23/NA | 1414393/214833/2029180611/40429995/23.99/20.27
G2 F0 2235447/535868/NA/108826256/10.54/NA | 805182/198438/1124289854/36514710/35.92/33.34
G2 F1 2196496/531932/NA/109585541/9.46/NA | 1106957/256317/1561988668/47981927/27.92/25.39
G2 F2 4794095/1050582/NA/216741202/4.95/NA | 1747680/417098/2493618991/78161687/17.45/15.77
G2 F3 2328605/595371/NA/125630468/9.76/NA | 818539/240091/1142389574/47076456/36.87/35.23
G2 F4 3983698/935261/NA/198005460/6.06/NA | 1235995/377688/1745015470/75628722/22.99/21.88
G2 F5 3995945/827623/NA/175355068/6.15/NA | 1847389/551672/2633258116/110901165/15.36/14.42
G2 F6 2408517/563820/NA/125148620/10.08/NA | 960849/383340/1332743752/79495287/27.89/28.50
G4 F0 2678427/668146/NA/135706688/9.17/NA | 749238/314824/1013616065/58961854/29.90/31.85
G4 F1 2616723/665719/NA/137458827/8.21/NA | 992687/559269/1367506949/107498937/24.20/27.34
G4 F2 3639339/1111279/NA/232130039/6.37/NA | 1333566/643582/1858235724/124301166/20.28/21.71
G4 F3 2668369/684823/NA/145803571/8.61/NA | 697577/616779/938500175/123555732/29.67/39.43
G4 F4 2824169/758005/NA/165196432/7.83/NA | 836444/636446/1129373115/129579826/27.45/34.49
G4 F5 3726447/1273917/NA/278525294/5.85/NA | 1170656/968079/1618987173/197166772/18.15/22.95
G4 F6 3048204/772334/NA/174448836/7.72/NA | 759365/823016/1004629313/174385107/26.57/38.29
```

GE20 UP ledger each arm `source/plan/gen/offer/copied; TCP Mbps; CPU s/business GiB; TX/RX packets; TX bytes` (business unit distinct from outer). Auto separate hosts, XDP incomplete voice helper, actual TCP/FEC/Stop valid. G2F5 Divert UDP pace not qualified.

```text
N F0 18058512346 75096/15472/15472/NA/15472;10.11;97.73;102239/41891;NA | 75040/15776/15776/NA/15776;9.88;143.11;102821/41847;121716023
N F1 18059745718 51219/17367/17367/NA/17367;4.77;145.56;78069/34513;NA | 78903/23183/23183/NA/23183;11.68;221.63;113427/46303;137951694
N F2 18058184251 155463/61938/61938/NA/61938;31.19;45.21;232393/66241;NA | 110989/45201/45201/NA/45201;20.51;114.60;169054/60364;218099517
N F3 18059126108 381274/192938/192938/NA/192938;87.05;25.27;590590/99352;NA | 199316/101557/101557/NA/101557;46.17;59.05;316975/83079;433986307
N F4 18059555492 727023/548780/548780/NA/548780;181.36;20.84;1289712/142063;NA | 522147/394824/394820/NA/394816;139.66;48.39;931267/125150;1325425099
N F5 18057248906 693758/693758/693669/NA/693655;172.41;30.32;1400468/170532;NA | 316592/316592/316532/NA/316496;84.38;94.98;650103/188790;914539776
N F6 18059675172 886590/1111609/1111609/NA/1111609;237.36;21.61;2009403/216326;NA | 521377/654083/654071/NA/654067;145.83;56.41;1190417/336952;1696719611
N Auto 18057308582 776578/972044/972044/NA/972044;136.90;NA;NA;NA (valid TCP/Stop; helper voice gate failed) | 489306/611103/611062/NA/611044;136.4827;57.009;1115625/323771;1588957041 (supplement 18058414245)
G2 F0 18057509201 609628/86245/86173/86173/86173;135.81;33.33;1437302/181010;NA | 314737/47047/46430/46430/46430;71.43;82.85;760037/129433;1048835911
G2 F1 18057888547 766492/198794/198782/198782/198782;178.11;21.24;1974056/246409;NA | 600740/156587/147470/147470/147470;155.80;46.95;1538574/236313;2183812889
G2 F2 18057633870 787553/301964/296990/296990/296990;172.70;29.40;2219154/223991;NA | 417701/161902/135022/135022/135022;104.69;68.60;1154716/181100;1625104050
G2 F3 18059516311 924149/465899/455963/455963/455963;179.58;32.62;2807770/294312;NA | 292356/149820/116142/116142/116142;73.32;96.22;861666/193655;1197079982
G2 F4 18057079617 600637/455736/396294/396294/396294;111.18;55.88;2044587/264094;NA | 174703/134403/80490/80490/80490;40.80;150.77;542413/164744;729959107
G2 F5 18057484609 478743/478743/468190/468190/468190;107.54;51.40;1945981/275281;NA | 234949/234949/123125/123125/123125;57.98;125.63;755199/218895;1038264450
G2 F6 18058614180 571220/722113/717712/717712/717712;138.51;30.45;2620272/431950;NA | 476512/602060/347928/347928/347928;120.28;65.25;1706937/367949;2372484373
G4 F0 18057234511 327404/48950/48915/48915/48910;72.12;76.50;1600866/256044;NA | 232430/35809/31519/31519/17243;50.54;161.20;769136/230446;1025939126
G4 F1 18057988797 261957/72506/72325/72325/72305;53.46;93.98;1420828/252090;NA | 238580/65251/57861/57861/21532;40.76;207.15;672313/243928;892881005
G4 F2 18057489533 388933/152173/151960/151960/151928;87.16;61.14;2258302/366910;NA | 250093/99474/71645/71645/39307;55.39;144.61;1026681/353762;1391439314
G4 F3 18060015927 287514/147905/147397/147397/147357;59.24;93.99;1841224/310802;NA | 246503/126516/67483/67483/32844;50.51;170.27;878513/269548;1185163246
G4 F4 18060545386 277386/211714/206680/206680/206455;60.39;94.42;2018358/317698;NA | 237991/182375/72615/72615/38867;48.53;161.36;839478/311876;1116841543
G4 F5 18059198005 184905/184905/173615/173615/173598;34.98;139.60;1505076/270060;NA | 190728/190728/59396/59396/37705;38.51;231.86;744878/326704;982326919
G4 F6 18060126009 209647/268880/252276/252276/252056;42.00;130.88;1920782/334065;NA | 249584/317559/81168/81168/34771;40.46;208.50;647871/354229;829905414
```

GE20 outer metrics each line `XDP CPU s/Mpkt / Divert CPU s/Mpkt / Divert s/outerGiB / Divert RX bytes`. TX bytes & packets in prior table. Do not invent XDP TX bytes.

```text
N F0 30.46/43.53/52.13/7984287
N F1 30.12/71.41/83.30/9073031
N F2 19.83/43.72/46.79/12085651
N F3 13.14/28.36/27.03/16587202
N F4 10.81/26.25/22.05/25285457
N F5 13.64/39.39/37.27/37541968
N F6 9.43/22.10/20.57/65298585
N Auto NA/22.19/20.76/62912600 (separate supplement)
G2 F0 11.48/27.49/24.42/26403478
G2 F1 6.98/16.90/14.43/48243478
G2 F2 8.52/22.12/19.08/37627313
G2 F3 7.74/27.61/25.29/40180485
G2 F4 11.07/36.30/36.00/35772923
G2 F5 10.23/30.99/29.85/47439447
G2 F6 5.67/15.54/14.11/80917418
G4 F0 12.28/33.86/33.86/47161552
G4 F1 12.47/38.37/40.02/50257656
G4 F2 8.37/24.06/24.35/73454077
G4 F3 10.72/31.11/30.86/57561669
G4 F4 10.11/28.27/29.51/67289057
G4 F5 11.53/34.81/37.98/72090857
G4 F6 10.17/35.04/41.57/77018411
```

## Representative actual downlink

[Clean DOWN 52316001911](https://github.com/lly8666/wbd-next/actions/runs/52316001911) and [GE20 DOWN 52316001987](https://github.com/lly8666/wbd-next/actions/runs/52316001987), max grade and Auto only, **main data sender is Linux**, Windows reverse ACK/small-source path alone has Windows math ledger. Seven pairs /14 actual SHA and Stop; Clean Auto remaining runner WSL import did not begin business as of archive, no result and no second supplement. Linux old Game does not separately log math-generated rows, do not equate offered with generated. Windows receive systematic/recovered candidate counts not unique repair delivery. XDP/Divert order:

| Stress/mode artifact | Linux plan / generated or offered / actual copy XDP | Linux plan / generated or offered / actual copy Divert | Linux copy % XDP / Divert | Windows reverse plan/gen/copy XDP | Windows reverse plan/gen/copy Divert | TCP Mbps XDP / Divert |
|---|---|---|---|---|---|---|
|Clean Normal F6 18057558735|1040135/1039585/1039510|837129/836519/836430|99.94/99.92|509711/509711/509711|401392/401392/401392|242.26/193.99|
|GE20 Normal F6 18057419027|535125/528588/527769|435311/428082/426912|98.63/98.07|116046/116046/116046|101255/101024/100983|120.23/92.54|
|GE20 Normal Auto 18057154804|532592/525359/524514|450103/446348/445770|98.48/99.04|113359/113343/113342|97740/97732/97722|123.16/101.18|
|Clean Game2 F6 18059985682|698834/695929/695925|534342/524872/524832|99.58/98.22|112980/112781/112781|108288/100044/100044|157.64/119.44|
|GE20 Game2 F6 18059027234|496627/488306/488300|438958/427418/427412|98.32/97.37|182361/182282/182282|167325/157507/157507|108.51/94.70|
|Clean Game4 F6 18060441278|280968/245336/245332|232414/189069/189061|87.32/81.35|74113/74084/74084|74855/70516/70516|59.96/48.66|
|GE20 Game4 F6 18057679308|209675/184330/184326|171821/148421/148409|87.91/86.37|112055/112030/112030|84777/81459/81456|43.07/34.11|

Normal Linux generation high, Game2 server ~97.37–99.58% actual, Game4 server ~81–88% (both Windows backend cases) actual. This is a separate Linux sending issue, not direct evidence of a Windows RX FEC generation failure. All fourteen direct controls have zero loss; clean all UDP zero missing; GE20 Normal UDP small/bulk 14/68 and15/64 in Fixed6,13/63 and11/79 Auto; GE20 Game2 0/18 and0/23; GE20 Game4 0/0. Clean Divert three cases each had ≥5 whole-host busy samples, not equal-resource comparisons.

```feature-impact
{"kind":"updated","ids":["game-fixed-fec"],"reason":"Archive H3316 all-grade actual WinXDP/WinDivert repair generation/first logical M4 audit, raw receipt evidence, separate Linux downlink TX results and unresolved deficits. No production behavior or defaults changed."}
```
