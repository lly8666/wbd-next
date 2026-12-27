# H3301 D Linux local ACK policy actual business (not selected)

Candidate immutable source f15db518385d1f20c0b7d8ff2aecf9e10fbea24c, exact native build 52080630789 (first native workflow 52079986313 had interleaved --nocapture stderr strict grep error, product unchanged; no first-build business result). [Actions 52081700378](https://github.com/lly8666/wbd-next/actions/runs/52081700378), x64 pair order OFF→ON, ARM ON→OFF. x64 artifact 17965535741 digest ef0c43a235b64f9215c21b3116c03a7271c6999dd9d9784e6aff349e2c51147c; ARM artifact 17964049615 digest sha256:449a9be7e38cb1bcba9054b373f83f32617655c62018548f4cea7ca4206aea00. Explicit client WBD_H3301_LOCAL_ACK=0/1 enables observation in both; server0, same candidate code and binary. H3271 original defaults, H3299 explicit0. Fixed6 GE20/400ms,120s, unlimited mixed 2UP+2DOWN, single core client/server, actual native data path. Both arch real four-arm 16/16 TCP hashes/EOF, 32/32 short. No startup/Stop error, all pending=0.

**The mechanism works but not a sufficient default selection.** x64 pure/writev ACKs −12.25%, ARM −6.02%; normalized by incoming Local DATA −6.46% / −7.90%. Actual deferred opportunities 187222 and221188, exactly settled, none pending. Estimated ACK-only CPU 13.245→12.799s /12.842→12.173s; owner total CPU76.973→75.821s /71.404→71.869s. Baseline ACK syscall alone approx17–18% of owner CPU; reduction from D only0.45–0.67s per session, not enough to remove main saturation. This comparison does NOT measure all ACK-generating state-machine work, and sampled syscall CPU estimates aren't process-wide. x64 total throughput −1.72% and unit CPU client+1.13% server+2.64%; ARM total +3.0%, unit client−2.35% server−1.46%. Both platforms down retries remain ≈4.3–5.1% after D, client Middle near saturation. Keep product OFF, retain diagnostic and targeted experimental evidence, no further blind trials.

|Arm|formal TX UP/DOWN Mbps|RX UP/DOWN Mbps|logical retry UP/DOWN %|RTO UP/DOWN|client credit refused M/L/E; peak|client/server CPU s/GiB|
|---|---|---|---|---|---|---|
|x64/OFF|131.395/180.897|130.994/180.172|0.087/4.718|1/2|111282, 6, 0; 1028|25.529/24.878|
|x64/ON|123.098/185.244|121.973/183.833|0.103/4.309|0/1|101308, 19, 0; 1026|25.817/25.534|
|ARM64/ON|143.013/216.247|142.478/214.685|0.040/5.065|1/0|149962, 9, 0; 1018|21.893/21.841|
|ARM64/OFF|140.107/208.212|139.365/207.352|0.033/5.243|1/0|149717, 54, 0; 1028|22.421/22.164|

|Arm|CPU0–3 mean% / ≥95 count of119|Ping success P99/max ms|short ≤2s P99/max ms|UDP lost small UP/DOWN,large UP/DOWN each6000|
|---|---|---|---|---|
|x64/OFF|94.46(100)/11.05(0)/92.66(90)/10.36(0)|290/293 428/870|8/8 876.05/887.831|15/7/4/3|
|x64/ON|94.09(97)/11.43(0)/93.44(91)/10.35(0)|290/293 425/831|8/8 828.563/861.331|7/2/5/3|
|ARM64/ON|92.82(97)/92.73(95)/7.87(0)/7.94(0)|290/294 425/852|8/8 867.607/899.786|6/14/12/7|
|ARM64/OFF|92.23(96)/91.46(88)/7.82(0)/8.01(0)|290/296 426/868|8/8 854.937/905.018|10/6/9/6|

## Local ACK source reasons and per-flow audit

Reason columns may overlap by design; don't require their sum equals pure. D deferred count conserved with settled+pending. Pure matches actual TUN ACK-only calls in each arm. In these mixed application flows, Local ACK opportunities are mainly the uploads into local user space; Local outbound data paths for downloading use piggyback. Short connections had no opportunities, preserving immediate/quick path. Local ports 18480/18481 and18482/18483 map to the four bulk flows, 18501 short. Each record is a distinct tuple, not tracked across arms as port changes.

|Arm|data_in|pure|piggyback|control|immediate|quick|cumulative|timer|drained|window|other_pure|opportunities|deferred|relay_acks|timer_acks|settled|pending|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|x64/OFF|1590966|1133231|2051345|24|421960|1760|543501|7|0|165759|244|278337|0|0|0|0|0|
|x64/ON|1492365|994362|2100660|24|416633|2111|405941|275|7572|161513|317|187222|187222|7572|265|187222|0|
|ARM64/ON|1733963|1146702|2452253|24|472593|2521|475625|300|10519|184828|316|221188|221188|10519|289|221188|0|
|ARM64/OFF|1699317|1220215|2361121|24|462487|2044|573821|29|0|181561|273|286622|0|0|0|0|0|

|Arm/src-dst|data_in|pure|piggyback|control|immediate|quick|cumulative|timer|drained|window|other_pure|opportunities|deferred|relay_acks|timer_acks|settled|pending|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|x64/OFF/18501-57937|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|x64/OFF/18501-48401|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|x64/OFF/18501-39491|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|x64/OFF/18501-33831|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|x64/OFF/18501-41309|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|x64/OFF/18501-43039|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|x64/OFF/18501-34263|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|x64/OFF/18501-47087|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|x64/OFF/18482-34717|0|1|1032540|2|1|0|0|0|0|0|0|0|0|0|0|0|0|
|x64/OFF/18483-46903|0|1|1018773|2|1|0|0|0|0|0|0|0|0|0|0|0|0|
|x64/OFF/18481-49469|791247|565842|0|2|213203|869|268465|7|0|83174|124|136878|0|0|0|0|0|
|x64/OFF/18480-54915|799711|567371|0|2|208747|883|275036|0|0|82585|120|141459|0|0|0|0|0|
|x64/ON/18501-37721|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|x64/ON/18501-60595|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|x64/ON/18501-40243|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|x64/ON/18501-42825|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|x64/ON/18501-44303|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|x64/ON/18501-41809|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|x64/ON/18501-40109|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|x64/ON/18501-44851|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|x64/ON/18483-56443|0|1|1109933|2|1|0|0|0|0|0|0|0|0|0|0|0|0|
|x64/ON/18480-34511|746258|498794|0|2|210560|1088|202080|129|3764|81005|168|93189|93189|3764|124|93189|0|
|x64/ON/18482-55667|0|1|990695|2|1|0|0|0|0|0|0|0|0|0|0|0|0|
|x64/ON/18481-39007|746099|495550|0|2|206063|1015|203861|146|3808|80508|149|94033|94033|3808|141|94033|0|
|ARM64/ON/18501-43067|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|ARM64/ON/18501-39621|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|ARM64/ON/18501-49087|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|ARM64/ON/18501-35861|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|ARM64/ON/18501-43159|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|ARM64/ON/18501-33351|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|ARM64/ON/18501-56421|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|ARM64/ON/18501-49737|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|ARM64/ON/18482-43555|0|1|1251607|2|1|0|0|0|0|0|0|0|0|0|0|0|0|
|ARM64/ON/18481-43401|881004|579045|0|2|235912|1345|243159|159|5311|92995|164|113739|113739|5311|148|113739|0|
|ARM64/ON/18483-57341|0|1|1200614|2|1|0|0|0|0|0|0|0|0|0|0|0|0|
|ARM64/ON/18480-46491|852951|567639|0|2|236671|1168|232466|141|5208|91833|152|107449|107449|5208|141|107449|0|
|ARM64/OFF/18501-40841|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|ARM64/OFF/18501-53371|1|2|5|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|ARM64/OFF/18501-54741|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|ARM64/OFF/18501-56735|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|ARM64/OFF/18501-59537|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|ARM64/OFF/18501-45209|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|ARM64/OFF/18501-36437|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|ARM64/OFF/18501-50225|1|2|4|2|1|1|0|0|0|0|0|0|0|0|0|0|0|
|ARM64/OFF/18481-49777|832879|596829|0|2|224198|1099|282643|8|0|88740|141|140305|0|0|0|0|0|
|ARM64/OFF/18483-58269|0|1|1163104|2|1|0|0|0|0|0|0|0|0|0|0|0|0|
|ARM64/OFF/18482-53927|0|1|1197984|2|1|0|0|0|0|0|0|0|0|0|0|0|0|
|ARM64/OFF/18480-58875|866430|623368|0|2|238279|937|291178|21|0|92821|132|146317|0|0|0|0|0|

## Actual TUN write attempts and sampled cost

Every observed attempt in all categories is writev here, no errors/failed logical frames; data GSO frame multiplicity distinguishes logical packets from actual syscall. Sampled CPU estimate = max(0,sample_cpu_total/cpu_samples − calibration_cpu_total/cal_samples) × calls. Calibration measures clock cost outside owner duration, not profiling entire packet path. Wall and CPU separately; wall sample mean may include scheduling and blocked time. 1/256 varying ordinal sample. 

|Arm|owner CPU s|CPU calibration count/total ns|wall calibration count/total ns|ACK pure per DATA-in|
|---|---:|---|---|---:|
|x64/OFF|76.973|256/167473|256/330020|0.712291|
|x64/ON|75.821|256/181562|256/359766|0.666299|
|ARM64/ON|71.869|256/80760|256/166773|0.661319|
|ARM64/OFF|71.404|256/82456|256/183934|0.718062|

|Arm/category|calls write/writev|logical frames|success calls/frames|sample CPU count/ns|sample wall count/ns|estimate CPU s|mean wall us|
|---|---|---:|---|---|---|---:|---:|
|x64/OFF/ack_only|0/1133231|1133231|1133231/1133231|4427/54636926|4427/138160395|13.2447|31.209|
|x64/OFF/data_single|0/11700|11700|11700/11700|45/1110591|45/3707092|0.2811|82.380|
|x64/OFF/data_gso|0/86692|2039645|86692/2039645|338/8628000|338/22978613|2.1562|67.984|
|x64/OFF/other|0/24|24|24/24|1/51858|1/85499|0.0012|85.499|
|x64/ON/ack_only|0/994362|994362|994362/994362|3884/52746476|3884/139519018|12.7987|35.921|
|x64/ON/data_single|0/12843|12843|12843/12843|50/1350276|50/2549614|0.3377|50.992|
|x64/ON/data_gso|0/89579|2087817|89579/2087817|350/9279018|350/20816139|2.3113|59.475|
|x64/ON/other|0/24|24|24/24|1/55904|1/88816|0.0013|88.816|
|ARM64/ON/ack_only|0/1146702|1146702|1146702/1146702|4480/48971448|4480/140323043|12.1730|31.322|
|ARM64/ON/data_single|0/13804|13804|13804/13804|54/611208|54/1617128|0.1519|29.947|
|ARM64/ON/data_gso|0/104924|2438449|104924/2438449|410/9660808|410/22105774|2.4392|53.917|
|ARM64/ON/other|0/24|24|24/24|1/48168|1/63978|0.0011|63.978|
|ARM64/OFF/ack_only|0/1220215|1220215|1220215/1220215|4766/51695336|4766/144677460|12.8423|30.356|
|ARM64/OFF/data_single|0/11940|11940|11940/11940|47/712656|47/1996246|0.1772|42.473|
|ARM64/OFF/data_gso|0/97072|2349181|97072/2349181|379/9311584|379/22029174|2.3537|58.124|
|ARM64/OFF/other|0/24|24|24/24|1/49752|1/67210|0.0012|67.210|

## Per-flow and worker CPU

|Arm/flow|TX Mbps|formal RX Mbps|RX max gap ms|zero receive seconds|
|---|---:|---:|---:|---:|
|x64/OFF/0|66.095|65.911|939.048|0|
|x64/OFF/1|65.300|65.083|1016.969|0|
|x64/OFF/2|91.056|90.686|950.657|0|
|x64/OFF/3|89.841|89.486|1139.460|0|
|x64/ON/0|61.538|60.922|949.967|0|
|x64/ON/1|61.560|61.051|916.886|0|
|x64/ON/2|87.364|86.687|1136.054|0|
|x64/ON/3|97.880|97.147|865.686|0|
|ARM64/ON/0|70.276|70.004|915.779|0|
|ARM64/ON/1|72.736|72.475|911.228|0|
|ARM64/ON/2|110.371|109.603|899.425|0|
|ARM64/ON/3|105.876|105.082|917.687|0|
|ARM64/OFF/0|71.439|70.873|880.438|0|
|ARM64/OFF/1|68.669|68.491|882.702|0|
|ARM64/OFF/2|105.644|105.205|883.644|0|
|ARM64/OFF/3|102.568|102.146|936.984|0|

- x64/OFF: server:wbd-original-m4:2487 19.916% [2], ≥95 0; server:wbd-original-m4:2488 70.336% [2], ≥95 0; client:wbd-v4-shared-t:2472 5.908% [0], ≥95 0; client:wbd-original-m4:2498 23.622% [0], ≥95 0; client:wbd-original-m4:2499 63.462% [0], ≥95 0.
- x64/ON: server:wbd-original-m4:3223 19.899% [2], ≥95 0; server:wbd-original-m4:3224 71.143% [2], ≥95 0; client:wbd-v4-shared-t:3208 5.723% [0], ≥95 0; client:wbd-original-m4:3234 23.950% [0], ≥95 0; client:wbd-original-m4:3235 62.765% [0], ≥95 0.
- ARM64/ON: server:wbd-original-m4:2475 21.655% [1], ≥95 0; server:wbd-original-m4:2476 69.420% [1], ≥95 0; client:wbd-v4-shared-t:2460 5.303% [0], ≥95 0; client:wbd-original-m4:2486 26.992% [0], ≥95 0; client:wbd-original-m4:2487 59.387% [0], ≥95 0.
- ARM64/OFF: server:wbd-original-m4:3186 21.420% [1], ≥95 0; server:wbd-original-m4:3187 68.244% [1], ≥95 0; client:wbd-v4-shared-t:3171 5.336% [0], ≥95 0; client:wbd-original-m4:3197 26.714% [0], ≥95 0; client:wbd-original-m4:3198 59.042% [0], ≥95 0.

No further experiment started.
