"""One concrete kernel impairment / offer profile, shared across both OS processes.
This is TEST infrastructure only; a configured tc bandwidth is not measured throughput.
"""
PROFILES = {
    # One-port protected shared server: real 200ms each way, no loss/rate cap.
    "rotation-400ms-loss0": {"delay_ms":200,"loss_pct":0,"tc_mbit":None,
                              "offered_mbps":0.0,"duration_s":150},
    "n0": {"delay_ms":300,"loss_pct":0,"tc_mbit":None,
           "offered_mbps":10.0,"duration_s":240},
    "p200-250m-30p": {"delay_ms":200,"loss_pct":30,"tc_mbit":250,
                       "offered_mbps":250.0,"duration_s":60},
}
def get_profile(name, side=None, configfile=None):
    if name == "h3217-up50-ge20":
        if side not in ("windows","linux"):raise ValueError("exact weak-up direction required")
        return {"delay_ms":50,"loss_pct":20,"ge20":True,"tc_mbit":50 if side=="windows" else 250,
                "limit":512 if side=="windows" else 4096,"offered_mbps":0.0,"duration_s":40}
    if name == "v2":
        if side not in ("windows", "linux") or not configfile:
            raise ValueError("V2 requires exact side and scenario file")
        try:
            from .m0_wl_perf_v2_config import read_scenario, profile
        except ImportError:
            from m0_wl_perf_v2_config import read_scenario, profile
        return profile(read_scenario(configfile),side)
    return PROFILES[name]

# The original Game cold TLS owner binds independent 443..446 server ports.
def ingress_ports_for_mode(mode):
    if mode in ("game2", "game2-fec"):
        return (443, 444)
    if mode in ("game4", "game4-fec"):
        return (443, 444, 445, 446)
    return (443,)
