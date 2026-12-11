"""Aggregate Windows UP sender pacing versus socket-call time; no packet records."""
from bisect import bisect_right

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

if __name__=="__main__":
    selftest()
