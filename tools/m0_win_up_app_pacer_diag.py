"""Aggregate Windows UP sender pacing versus socket-call time; no packet records."""
from bisect import bisect_right
import json,sys,time

# Eight fixed buckets. Last bucket is >= 500ms; clocks are sender-local.
LIMITS_US=(100,500,1000,5000,20000,100000,500000)

class AppPacer:
    def __init__(self,start,seconds,rate):
        self.start=start
        self.deadline=start+seconds
        self.bps=rate*125000
        self.previous_return=start
        self.attempts=self.successes=self.timeouts=self.short_sends=0
        self.bytes_by_pacer=self.bytes_by_return=self.bytes_after_pacer=0
        self.late_hist=[0]*8
        self.call_hist=[0]*8
        self.late_us=self.call_us=self.timeout_us=self.account_us=self.rebase_us=0
        self.late_max_us=self.call_max_us=0

    def _us(self,start,end):
        # Clip only contributions to the original business window, not raw max/hist.
        return max(0,round((min(end,self.deadline)-max(start,self.start))*1_000_000))

    def record(self,due,enter,leave,counted,n,requested):
        # A prior timeout retry uses the same due. Its call time must not also
        # be charged as a late scheduler wake on the next attempt.
        earliest=max(due,self.previous_return)
        late=max(0,round((enter-earliest)*1_000_000))
        call=max(0,round((leave-enter)*1_000_000))
        self.previous_return=leave
        self.attempts+=1
        self.late_hist[bisect_right(LIMITS_US,late)]+=1
        self.call_hist[bisect_right(LIMITS_US,call)]+=1
        self.late_us+=self._us(earliest,enter)
        self.call_us+=self._us(enter,leave)
        self.late_max_us=max(self.late_max_us,late)
        self.call_max_us=max(self.call_max_us,call)
        if counted is None:
            self.timeouts+=1
            self.timeout_us+=self._us(enter,leave)
        else:
            self.successes+=1
            self.short_sends+=int(n<requested)
            self.bytes_by_pacer+=n*int(counted<self.deadline)
            self.bytes_by_return+=n*int(leave<self.deadline)
            self.bytes_after_pacer+=n*int(counted>=self.deadline)
            self.account_us+=self._us(leave,counted)
            self.rebase_us+=self._us(due+n/self.bps,counted)

    def summary(self):
        return dict(schema="APP_PACER_V1",hist_bucket_upper_exclusive_us=list(LIMITS_US),
            attempts=self.attempts,successful_calls=self.successes,timeout_calls=self.timeouts,
            short_successful_calls=self.short_sends,
            accepted_in_original_window_bytes=self.bytes_by_pacer,
            returned_in_window_bytes=self.bytes_by_return,
            accepted_after_original_window_bytes=self.bytes_after_pacer,
            due_lateness_outside_send_us=self.late_us,due_lateness_max_us=self.late_max_us,
            due_lateness_hist=self.late_hist,send_call_us=self.call_us,
            send_call_max_us=self.call_max_us,send_call_hist=self.call_hist,
            timeout_call_us=self.timeout_us,post_send_to_original_accounting_us=self.account_us,
            non_banking_pacer_rebase_us=self.rebase_us)

def selftest():
    a=AppPacer(0,1,80)
    a.record(0,.050,.0502,.0503,65536,65536)
    b=AppPacer(0,1,80)
    b.record(0,0,.5,None,0,65536)
    b.record(0,.5001,.55,.5502,65536,65536)
    assert a.late_us==50000 and a.call_us==200 and a.account_us==100
    assert b.late_us==100 and b.call_us==549900 and b.timeout_us==500000
    assert a.bytes_by_pacer==b.bytes_by_pacer==65536
    assert a.rebase_us==43746 and b.rebase_us==543646
    c=AppPacer(0,1,80)
    c.record(.9,.9,.999,1.001,8192,65536)
    assert c.bytes_by_pacer==0 and c.bytes_by_return==c.bytes_after_pacer==8192
    assert c.account_us==1000 and c.call_us==99000 and c.short_sends==1
    assert all(sum(j.late_hist)==sum(j.call_hist)==j.attempts for j in (a,b,c))
    print("APP_PACER_V1 selftest 3/3: delay vs socket timeout vs cutoff")

def select_clock(mode):
    if mode not in ("monotonic","qpc"):
        raise ValueError("unknown UP pacing clock")
    def describe(name):
        i=time.get_clock_info(name)
        return dict(implementation=i.implementation,resolution_ns=round(i.resolution*1e9),
                    monotonic=i.monotonic,adjustable=i.adjustable)
    mono,perf=describe("monotonic"),describe("perf_counter")
    if mode=="qpc" and (not perf["monotonic"] or perf["adjustable"]
            or "QueryPerformanceCounter" not in perf["implementation"] or perf["resolution_ns"]>100_000):
        raise RuntimeError("UP QPC unavailable; no fallback")
    return getattr(time,"perf_counter" if mode=="qpc" else "monotonic"),dict(
        arm=mode,python=sys.version,stock_monotonic=mono,perf_counter=perf)

def _clock_pace(clock,sleep,seconds):
    from m0_winxdp_pressure_tcp import BLOCK,pressure_next_due
    start=clock()
    deadline=start+seconds
    due=start
    n=len(BLOCK)
    count=0
    while (now:=clock())<deadline:
        left=due-now
        if left>0:
            sleep(min(left,.02))
            continue
        # No network/business I/O: exercise the original unslept due rule only.
        count+=1
        due=pressure_next_due(due,n,80,now)
    assert count*n<=80*125000*seconds+n,"not the original bounded 80M schedule"
    return dict(calibration_blocks=count,calibration_mbps=count*n*8/seconds/1e6,seconds=seconds)

def clock_gate():
    old,old_receipt=select_clock("monotonic")
    new,new_receipt=select_clock("qpc")
    if old_receipt["stock_monotonic"]["implementation"]==new_receipt["perf_counter"]["implementation"]:
        print("WBD_UP_APP_CLOCK_GATE "+json.dumps({"status":"NO_CLOCK_CONTRAST",**old_receipt}),flush=True)
        raise SystemExit(2)
    first=_clock_pace(old,time.sleep,6)
    second=_clock_pace(new,time.sleep,6)
    print("WBD_UP_APP_CLOCK_GATE "+json.dumps({"status":"CLOCK_ALIASES_DISTINCT",
        "stock":{**old_receipt,**first},"candidate":{**new_receipt,**second}}),flush=True)

def clock_selftest():
    import math
    class Fake:
        def __init__(self,step):self.step=step;self.t=0
        def clock(self):return math.floor(self.t/self.step)*self.step if self.step else self.t
        def sleep(self,s):self.t+=max(s,0.0000001)
    coarse=Fake(1/64)
    precise=Fake(0)
    bad=_clock_pace(coarse.clock,coarse.sleep,1)
    good=_clock_pace(precise.clock,precise.sleep,1)
    assert 65<bad["calibration_mbps"]<70<good["calibration_mbps"]<81,(bad,good)
    late=Fake(0)
    def delay(s):late.sleep(s+.02)
    delayed=_clock_pace(late.clock,delay,1)
    assert delayed["calibration_blocks"]<good["calibration_blocks"],"late wake banked a burst"
    print("APP_PACER_CLOCK selftest: coarse, precise and no backlog catchup")

if __name__=="__main__":
    if sys.argv[1:]==["--clock-gate"]:
        clock_gate()
    else:
        assert not sys.argv[1:]
        selftest()
        clock_selftest()
