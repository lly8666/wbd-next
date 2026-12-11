"""One Windows application-gap pulse for an owned synthetic downlink only."""
import os

class GapPulse:
    def __init__(self,start,set_on,set_off):
        self.start=start
        self.set_on=set_on
        self.set_off=set_off
        self.last=None
        self.trigger=None
        self.resume=None
        self.is_set=False

    def timeout(self,now):
        if self.trigger is not None or self.last is None:return
        elapsed=now-self.start
        if 10<=elapsed<295 and now-max(self.last,self.start+10)>=2:
            self.set_on()
            self.trigger=elapsed
            self.is_set=True

    def receive(self,now):
        self.last=now
        if self.is_set:
            self.set_off()
            self.is_set=False
            self.resume=now-self.start

    def finish(self):
        if self.is_set:
            self.set_off()
            self.is_set=False
        return {"status":"PULSED" if self.trigger is not None else "NO_STEADY_GAP",
                "trigger_relative_s":self.trigger,"recovered_relative_s":self.resume}

class RollingGapPulse:
    """At most three real steady receive gaps; a recovered pulse frees the event."""
    def __init__(self,start,set_on,set_off):
        self.start=start
        self.set_on=set_on
        self.set_off=set_off
        self.last=None
        self.episodes=[]
        self.is_set=False
    def timeout(self,now):
        if self.is_set or len(self.episodes)>=3 or self.last is None:return
        elapsed=now-self.start
        if 10<=elapsed<295 and now-max(self.last,self.start+10)>=2:
            self.set_on()
            self.episodes.append({"trigger_relative_s":elapsed,"recovered_relative_s":None})
            self.is_set=True
    def receive(self,now):
        self.last=now
        if self.is_set:
            self.set_off()
            self.is_set=False
            self.episodes[-1]["recovered_relative_s"]=now-self.start
    def finish(self):
        if self.is_set:
            self.set_off()
            self.is_set=False
        return {"status":"PULSED" if self.episodes else "NO_STEADY_GAP","episodes":self.episodes}

class LocalEvent:
    def __init__(self):
        import ctypes
        from ctypes import wintypes as wt
        run=os.environ["GITHUB_RUN_ID"]
        attempt=os.environ["GITHUB_RUN_ATTEMPT"]
        assert os.name=="nt" and os.environ["GITHUB_ACTIONS"]=="true" and run.isdecimal() and attempt.isdecimal()
        self.name="Local\\WbdM0DownAppGap-"+run+"-"+attempt
        self.k=ctypes.WinDLL("kernel32",use_last_error=True)
        self.k.CreateEventW.argtypes=[ctypes.c_void_p,wt.BOOL,wt.BOOL,wt.LPCWSTR]
        self.k.CreateEventW.restype=wt.HANDLE
        for fn in (self.k.SetEvent,self.k.ResetEvent,self.k.CloseHandle):
            fn.argtypes=[wt.HANDLE]
            fn.restype=wt.BOOL
        ctypes.set_last_error(0)
        self.handle=self.k.CreateEventW(None,1,0,self.name)
        code=ctypes.get_last_error()
        if not self.handle:raise ctypes.WinError(code)
        if code==183:
            self.close()
            raise RuntimeError("owned fixture event name already in use")

    def set(self):
        if not self.k.SetEvent(self.handle):raise RuntimeError("fixture gap event signal failed")

    def reset(self):
        if not self.k.ResetEvent(self.handle):raise RuntimeError("fixture gap event reset failed")

    def close(self):
        if self.handle:
            self.k.CloseHandle(self.handle)
            self.handle=None

def selftest():
    a=[]
    g=GapPulse(100,lambda:a.append("set"),lambda:a.append("reset"))
    g.timeout(105.2)
    g.receive(106)
    g.timeout(109.9)
    g.timeout(111.99)
    assert not a
    g.timeout(112)
    g.timeout(112.5)
    assert a==["set"]
    g.receive(113.25)
    g.timeout(116)
    assert a==["set","reset"] and g.finish()=={"status":"PULSED","trigger_relative_s":12,"recovered_relative_s":13.25}
    a.clear()
    h=GapPulse(0,lambda:a.append("set"),lambda:a.append("reset"))
    h.receive(292)
    h.timeout(295)
    assert h.finish()["status"]=="NO_STEADY_GAP" and not a
    print("DOWN_APP_GAP_PULSE selftest: no startup/end trigger, exactly one pulse, actual receive resets")
    a.clear()
    j=RollingGapPulse(0,lambda:a.append("set"),lambda:a.append("reset"))
    j.receive(10);j.timeout(12);j.receive(13)
    j.timeout(15);j.timeout(55)
    assert a==["set","reset","set"] and j.is_set
    j.receive(75);j.timeout(77);j.receive(78);j.timeout(80)
    assert a==["set","reset"]*3
    assert j.finish()["episodes"][1]=={"trigger_relative_s":15,"recovered_relative_s":75}
    print("DOWN_APP_GAP_ROLLING_SELFTEST short releases, long held, three only")


if __name__=="__main__":
    selftest()
