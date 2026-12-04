# Weak download hidden origin fq cap correction

The accepted exact application results of run46445884607 are NOT unbounded-capacity qualification. Original clean ZIP 15392471107 shows both A/B stable ~5.98 MB/s (47.8 Mbps), 0 netem drops, no Rust ingress full, same plateau as 50M lane fixture. Source h.make installs origin app0 fq maxrate 50mbit. Weak fixture used same-kind tc qdisc replace root fq, which can retain unspecified maxrate; Linux sch_api same-kind change and sch_fq fq_change update flow_max_rate only if attribute supplied. Original fixture omitted actual origin qdisc readback; therefore strong cap hypothesis, not independently measured old kernel state yet. All prior weak performance numbers reclassify as suspected origin-cap-constrained, not valid evidence of uncapped limits; exact bytes/hash/EOF and Stop remain valid.

Fix fixture only: record origin qdisc before reset; explicitly delete and add fresh fq; require no maxrate in actual kernel readback. Reuse A artifact15390443488 (run46443667075), B artifact15389260405 (run46437217739) unchanged. Pilot 0% 400ms first, then 1/3/5% only after exact pilot. Same previous GE jitter profile, 120s, Normal OFF, MTU1460. No product change, no rebuild, no redundant native/full rotation matrix. Parent observed HEAD 9bb6619409a8b6c6a203518dfd69b87097d6aa15, no overlapping cap correction in checked parent delta.

Linux sources: https://kernel.googlesource.com/pub/scm/linux/kernel/git/stable/linux-stable/+/master/net/sched/sch_fq.c and https://code.googlesource.com/linux/torvalds/linux/+/dab01c597f6bd40e0efe7da967b8374ca1971b79/net/sched/sch_api.c.

```feature-impact
{"kind":"updated","ids":["linux-client-qos"],"reason":"Invalidate uncapped performance inference from hidden origin qdisc cap; verify exact frozen products without cap."}
```
