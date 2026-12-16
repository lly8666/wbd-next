"""Real runner create/read/remove/read-back preflight. No product build/run."""
import pathlib
from m0_h2955_isolate import Isolation,remove_owned_rule

def main():
    out=pathlib.Path("result/h2958-preflight");out.mkdir(parents=True,exist_ok=True)
    obj=Isolation(out,{})
    try:
        # This is the existing fixture lease-specific rule. It cannot
        # block traffic with the runner's ordinary local addresses.
        obj.before_apply()
        assert len(obj.rules)==1 and obj.receipt["rules"][0]["persistent_rule"]["Name"]==obj.rules[0]
    finally:
        obj.close()
    receipt=obj.receipt["cleanup_attempts"][-1]["checks"]
    assert len(receipt)==1 and receipt[0]["before"]==1
    assert receipt[0]["persistent_after"]==receipt[0]["active_after"]==receipt[0]["after"]==0
    # Exercise the real OS absent-object case, not just a Python mock.
    repeat=remove_owned_rule(obj.rules[0])
    assert repeat["before"]==repeat["persistent_after"]==repeat["active_after"]==repeat["after"]==0
    obj.receipt["preflight_already_absent"]=repeat
    obj.receipt["preflight"]="PASS_ACTUAL_FIREWALL_CREATE_DELETE_BOTH_STORES"
    obj.save()
    print("H2958_FIREWALL_PREFLIGHT_PASS",flush=True)

if __name__=="__main__":main()
