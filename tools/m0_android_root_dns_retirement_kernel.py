"""Exercise the exact DNS retirement package on a stock Android kernel, independent of tunnel readiness."""
from contextlib import ExitStack
import json
import os
from pathlib import Path
import subprocess

from m0_android_root_fixture import adb, build_identity, emulator, guest, hosted, owned_dhcp, root_guest, wire

def main():
    hosted()
    proof={"schema":"M0_ANDROID_STOCK_KERNEL_DNS_RETIREMENT_V1","source":"4ba04945f7b6f31a7c1d05a95ee7c90f24163c1e",
           "harness":os.environ["GITHUB_SHA"],"result":"INCOMPLETE","business":"NOT_RUN","cellular":"NOT_RUN"}
    private=Path(os.environ["RUNNER_TEMP"])/"fec-stock-kernel-private"
    private.mkdir(mode=0o700)
    (Path(os.environ["RUNNER_TEMP"])/"wbd-stock-rootjournal-test").rename(private/"rootjournal.test")
    step="STOCK_BOOT"
    try:
        with wire("wifi"), ExitStack() as stack:
            stack.enter_context(owned_dhcp(private))
            stack.enter_context(emulator(private,medium="wifi",classic_wifi=True,api=36))
            ident=build_identity(api=36)
            assert ident["ro.build.version.sdk"]=="36" and ident["ro.product.cpu.abi"]=="x86_64"
            with root_guest() as enforcing:
                assert enforcing=="Enforcing"
                step="EXACT_OWNED_DUMMY_AND_LOOPBACK"
                d="/data/local/tmp/wbd-h3077-kernel-test"
                guest("mkdir","-m","700",d)
                try:
                    adb("push",private/"rootjournal.test",d+"/rootjournal.test",timeout=35)
                    guest("chmod","700",d+"/rootjournal.test")
                    try:
                        out=guest("env","WBD_DNS_CONNTRACK_TEST_NS=stock-avd",d+"/rootjournal.test","-test.run","^TestManagedDNSConntrackRetirementNamespace$",
                                  "-test.v",timeout=45)
                    except (RuntimeError,subprocess.TimeoutExpired) as error:
                        detail=str(error)
                        if "refuse stock-only fixture" in detail:
                            proof["result"]="STOCK_FIXTURE_IDENTITY_UNAVAILABLE"
                        elif "V4_PUBLIC_ANDROID_DNS4_UDP_STOP_FLOW_UNAVAILABLE" in detail:
                            proof["result"]="CT_NETLINK_UNAVAILABLE"
                        else:
                            for cls,signal in (("FIXTURE_NAT_UNAVAILABLE","Table does not exist"),
                                  ("FIXTURE_COMMAND_DENIED","Permission denied"),
                                  ("FIXTURE_INTERFACE_UNAVAILABLE","Operation not supported"),
                                  ("FIXTURE_SOCKET_FAILED","expected live relay")):
                                if signal in detail:
                                    proof["result"]=cls
                                    break
                        raise RuntimeError("stock isolated kernel test did not complete") from None
                    assert "--- PASS: TestManagedDNSConntrackRetirementNamespace" in out
                    assert "V4_PUBLIC_ANDROID_DNS4_UDP_STOP_FLOW_RETIRED count=1" in out
                    assert guest("getenforce")=="Enforcing"
                    proof["result"]="OWNED_OLD_MAPPING_RETIRED_ON_STOCK_KERNEL"
                    proof["retired"]=1
                    proof["same_socket_new_listener"]=True
                    proof["unrelated_mapping_unchanged"]=True
                    step="COMPLETE"
                finally:
                    guest("rm","-rf",d)
    finally:
        proof["stage"]=step
        Path("fec-stock-kernel-receipt.json").write_text(json.dumps(proof,indent=2)+"\n")
        print(json.dumps(proof),flush=True)

if __name__=="__main__":
    main()
