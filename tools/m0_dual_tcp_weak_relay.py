#!/usr/bin/env python3
"""Dedicated H2555 relay impairment entry; reuse actual H2228 topology/control."""
import json
import m0_h2228_three_runner_relay as h

def impair(loss,delay,model):
    loss=float(loss);delay=int(delay)
    # H2228 relay_net installs a clean IID qdisc before any measured leg.
    profiles=("internet","ge-fixed","ge-forward","iid-fixed","iid-jitter","iid-forward","iid-reverse","iid-ordered","ge-heavy","ge-severe","iid-heavy")
    h.guard((delay==0 and loss==0 and model in ("iid",*profiles)) or
        (model in profiles and delay==200 and loss in (0.,1.,3.,5.,10.)),"WEAK_PROFILE")
    ge_enabled=model in ("internet","ge-fixed","ge-forward","ge-heavy","ge-severe")
    jitter_by_role={"ge-heavy":(40,30),"ge-severe":(80,60),"iid-heavy":(40,30),"internet":(15,10),"ge-forward":(15,0),"iid-jitter":(15,10),"iid-forward":(15,0),"iid-reverse":(0,10),"iid-ordered":(15,10)}.get(model,(0,0))
    ordered=model=="iid-ordered"
    # Dedicated 1/3/5/10 set; the historical helper excludes 3%.
    # Same stationary GE equation, not an altered loss distribution.
    ge=None
    if loss and ge_enabled:
        target=loss/100
        bad=(target-.001)/(.9-.001)
        p=.25*bad/(1-bad)
        ge={"transition_good_bad_pct":round(p*100,6),
            "transition_bad_good_pct":25.0,"bad_loss_pct":90.0,
            "good_loss_pct":0.1,"analytical_mean_loss_pct":loss,
            "mean_bad_burst_packets":4.0}
    receipts={};jitter={};commands={}
    for role,dev in h.RDEV.items():
        # Clear between runs so Markov state and queued packets do not carry
        # across legs. Independent directional random streams.
        h.ns(h.ROUTER,"tc","qdisc","del","dev",dev,"root",allow_fail=True)
        j=jitter_by_role[0 if role=="client" else 1] if delay else 0
        terms=["delay",str(delay)+"ms"]
        if j:terms += [str(j)+"ms","50%","distribution","paretonormal"]
        extras=["loss","gemodel",str(ge["transition_good_bad_pct"])+"%","25%","90%","0.1%"] if ge else ["loss",str(loss)+"%"]
        # Linux netem rate path clamps the next deadline to the last queued
        # deadline, then adds serialization time. This is an order-preserving
        # contrast, not an identical marginal jitter distribution or capacity test.
        rate=["rate","10gbit"] if delay and ordered else []
        args=["tc","qdisc","replace","dev",dev,"root","handle","1:","netem",*terms,*extras,*rate,"limit","65536"]
        h.ns(h.ROUTER,*args)
        if delay:
            # Child FIFO does NOT prevent netem deadline sorting upstream.
            # Preserve the prior queue shape for every contrast.
            h.ns(h.ROUTER,"tc","qdisc","replace","dev",dev,"parent","1:1","handle","10:","pfifo","limit","65536")
        q=json.loads(h.ns(h.ROUTER,"tc","-s","-j","qdisc","show","dev",dev).stdout)
        h.guard(any(x.get("kind")=="netem" for x in q),"WEAK_NETEM_READBACK")
        if delay:h.guard(any(x.get("kind")=="pfifo" for x in q),"WEAK_FIFO_READBACK")
        receipts[dev]=q;jitter[role]=j if delay else 0;commands[role]=args
    return {"loss_target_pct":loss,"one_way_added_delay_ms":delay,
        "jitter_ms_by_egress":jitter,"jitter_correlation_pct":50 if any(jitter.values()) else 0,
        "distribution":"paretonormal" if any(jitter.values()) else None,"loss_model":model,"gilbert":ge,
        "qdisc_packet_limit":65536,"seed":None,
        "seed_note":"prior native runner tc lacks netem seed option; independent stochastic draws, no seed shopping",
        "bandwidth_rate_cap":"10gbit (deadline ordering contrast)" if delay and ordered else "NONE","apply_to":"RELAY_ROUTER_ONLY_EGRESS_BOTH_DIRECTIONS",
        "child_fifo":bool(delay),"netem_deadline_ordering":"rate_clamp" if delay and ordered else "time_sorted",
        "order_verified_by_capture":False,"qdiscs":receipts,"commands":commands,
        "no_tailscale_or_endpoint_qdisc_changed":True}

if __name__=="__main__":
    h.impair=impair
    h.main()
