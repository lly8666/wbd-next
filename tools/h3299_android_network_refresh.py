"""H3289 fixture-only fresh ordinary UID Network receipt before each unstarted leg."""
import json,time
from pathlib import Path
from m0_android_root_fixture import adb,guest,ns,CLIENT4,SERVER
from m0_android_root_business import instrumentation_fields,TRAFFIC_CLASS

def refresh_network(case,previous,device,medium):
    case=Path(case)
    assert guest("id","-u")=="0" and guest("getenforce")=="Enforcing"
    assert "wbdc0" not in guest("ip","-o","link","show")
    assert "wbds0" not in ns(SERVER,"ip","-o","link","show")
    transport={"wifi":"WIFI","ethernet":"ETHERNET"}[medium]
    assert previous["network_transport"]==transport and previous["network_ifname"]==device
    until=time.monotonic()+30;attempt=0
    while time.monotonic()<until:
        attempt+=1
        prefix=case/f"physical-network-attempt-{attempt:02d}"
        try:
            trace=adb("shell","am","instrument","-w","-r","-e","phase","network",
                      "-e","iface",device,"-e","ipv4",CLIENT4,"-e","transport",transport,TRAFFIC_CLASS,
                      timeout=max(3,min(12,int(until-time.monotonic()))))
            prefix.with_suffix(".log").write_text(trace)
            found=instrumentation_fields(trace)
            if ("INSTRUMENTATION_CODE: -1" in trace and found.get("result")=="PASS" and
                found.get("uid")==previous["uid"] and found.get("network_ifname")==device and
                found.get("network_ipv4")==CLIENT4 and found.get("network_transport")==transport and
                found.get("network_is_active")=="true" and found.get("network_cap_internet")=="true" and
                found.get("network_handle","").isdigit() and int(found["network_handle"])>0):
                (case/"physical-network-current.json").write_text(json.dumps(found))
                print("H3289_NETWORK_ACTIVE",json.dumps({"leg":case.name,"attempt":attempt,"same_handle":found["network_handle"]==previous["network_handle"],"network":found}),flush=True)
                return found
        except Exception as exc:
            prefix.with_suffix(".error.log").write_text(repr(exc))
        time.sleep(min(2,max(0,until-time.monotonic())))
    # Capture genuine diagnostics, without turning Wi-Fi off/on, creating
    # routes, forcing another Android Network, or bypassing product binding.
    for label,args in (("connectivity",("dumpsys","connectivity")),("wifi",("cmd","wifi","status")),("address",("ip","-4","addr","show","dev",device))):
        try:(case/f"physical-network-final-{label}.log").write_text(guest(*args,timeout=6))
        except Exception as exc:(case/f"physical-network-final-{label}.log").write_text(repr(exc))
    raise TimeoutError("H3289_PRE_PRODUCT no current actual ordinary UID active fixture Network")
