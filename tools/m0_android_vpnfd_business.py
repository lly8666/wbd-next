"""Run original WBD Normal product against the OS-consented stock-AOSP VPN."""
import json
import os
from ipaddress import ip_address, ip_network
from pathlib import Path
import re
import secrets
import subprocess
import tempfile
import time

from m0_android_root_business import LEASES, android_network, app_exchange, qualified_service
from m0_android_root_fixture import adb, build_identity, emulator, guest, hosted, owned_dhcp, wait_for, witness_links
from m0_android_root_dns_policy_check import witnessed_stock_root
from m0_android_root_managed_dns_check import managed_wire
from m0_android_vpnfd_probe import PACKAGE, agree_visible_system_dialog, products


class SystemVPNCase:
    system_vpn = True

    def __init__(self, uid, network, receipt):
        self.receipt = receipt
        self.network = network
        self.session = "wbd-vpnfd-" + secrets.token_hex(12)
        self.flags = ["--dev-android-vpn-session", self.session, "--dev-android-vpn-app-uid", str(uid)]

        if os.environ.get("H3073_HEALTH_RANGE") == "1":
            self.flags += ["--health.keepalive_min_seconds=2", "--health.keepalive_max_seconds=4"]

    def launch(self, out, client):
        def ready():
            if client.poll() is not None:
                raise RuntimeError("root carrier exited before declaring private VPN peer ready")
            return "WBD_ANDROID_SYSTEM_VPN_PEER_READY" in (out/"android-root-client.log").read_text()
        self.receipt["phase"]="ROOT_PEER_READY"
        wait_for(ready, 10, "root carrier did not declare private VPN peer ready")
        self.receipt["phase"]="LAUNCH_TEST_CONSENT_ACTIVITY"
        guest("am", "start", "-n", PACKAGE+"/.VpnFdProbe",
              "--es", "session", self.session, "--ez", "business", "true")
        self.receipt["phase"]="WAIT_SYSTEM_CONSENT_DIALOG"
        wait_for(agree_visible_system_dialog, 15, "stock user VPN consent dialog missing")
        self.receipt["phase"]="WAIT_NATIVE_READY"

    def tun_name(self, _out):
        self.receipt["phase"]="READ_BACK_OS_OWNED_TUN"
        app = guest("logcat","-d","-s","WBDVPNFD:I","*:S")
        assert all(marker in app for marker in ("CONSENT_GRANTED","OS_TUN_ESTABLISHED","ROOT_ACKED_OS_TUN"))
        interfaces = [(dev,ip) for dev,ip in re.findall(r"^[0-9]+:\s+(\S+)\s+inet\s+(\d+(?:[.]\d+){3})/32",guest("ip","-4","-o","addr","show"),re.M)
                      if ip_address(ip) in ip_network(LEASES)]
        assert len(interfaces)==1 and re.fullmatch(r"tun[0-9]+",interfaces[0][0])
        return interfaces[0][0]

    def exchange(self, out, lease, mtu):
        self.receipt["phase"]="ORDINARY_TCP_UDP"
        if os.environ.get("H3073_HEALTH_RANGE") == "1":
            log = (out/"android-root-client.log").read_text()
            assert "WBD_NATIVE_HEALTH_RANGE_EFFECTIVE min_seconds=2 max_seconds=4 " in log, "authenticated core did not read back 2-4 seconds"
            time.sleep(17)
            self.receipt["keepalive"] = {"authenticated_effective_range_seconds": [2, 4], "idle_seconds_before_business": 17, "per_probe_timing": "NOT_OBSERVED"}
        return app_exchange(out, lease, mtu, self.network, foreground=True)

    def stop(self):
        guest("am","force-stop",PACKAGE)



def product_status(text):
    known = (
        ("the selected Android network", "UNDERLAY"),
        ("cold receive done", "RECEIVE"),
        ("unexpected system TUN sender", "APP_UID"),
        ("invalid authenticated system VPN lease", "LEASE"),
        ("system VPN TUN address differs", "SYSTEM_TUN_ADDRESS"),
        ("system VPN TUN MTU differs", "SYSTEM_TUN_MTU"),
        ("system TUN handoff requires", "SYSTEM_TUN_FD"),
        ("i/o timeout", "TIMEOUT"),
        ("connection reset by peer", "PEER_HANGUP"),
        ("permission denied", "PERMISSION_DENIED"),
        ("invalid argument", "INVALID_ARGUMENT"),
    )
    for line in reversed(text.splitlines()):
        for phrase,label in known:
            if phrase.lower() in line.lower():
                return label
    return "UNCLASSIFIED"

def main():
    hosted()
    outer = int(os.environ.get("WBD_SYSTEM_VPN_OUTER", "4"))
    assert outer in (4, 6)
    output = Path(os.environ["RUNNER_TEMP"])/"wbd-system-vpn-business"
    output.mkdir()
    android, linux = (Path(os.environ[k]).resolve(strict=True) for k in ("ANDROID_NATIVE_PATH","LINUX_NATIVE_PATH"))
    result = {"status":"FAIL","stage":"BUILD_FIXTURE","scope":"STOCK_ANDROID_36_ORIGINAL_NORMAL_SYSTEM_VPN","physical":"NOT_RUN"}
    try:
        with tempfile.TemporaryDirectory() as d:
            temp = Path(d)
            apk,_binary = products(temp)
            result["stage"]="OWNED_NETWORK"
            with managed_wire(), owned_dhcp(output) as dhcp, emulator(output,"wifi",True,api=36):
                build_identity(api=36)
                adb("install",apk,timeout=45)
                guest("wm","dismiss-keyguard")
                uid = int(re.search(r"\buid:(\d+)\b",guest("pm","list","packages","-U",PACKAGE))[1])
                with witnessed_stock_root(result):
                    link = witness_links({},dhcp,require_ipv6=outer==6,medium="wifi")
                    temp /= "traffic"
                    temp.mkdir()
                    network=android_network(output,temp,link["guest_iface"],"wifi")
                    net=SystemVPNCase(uid,network,result)
                    result["stage"]="AUTHENTICATED_VPN_AND_ORDINARY_TCP_UDP"
                    out=output/"normal-vpn"
                    out.mkdir()
                    exits={}
                    try:
                        business=qualified_service(out,linux,android/"wbd-v4-client",android/"libwbd_engine.so",
                                                   link["guest_iface"],"normal6-default" if outer==6 else "normal4",network,
                                                   route_case=net,outer_mtu=1350,fixture_exit=exits,unpinned_ipv6_literal=outer==6)
                    finally:
                        result["root_process"]=exits
                        app=guest("logcat","-d","-s","WBDVPNFD:I","*:S")
                        result["app_stages"]={marker: marker in app for marker in (
                            "CONSENT_REQUESTED","CONSENT_GRANTED","OS_TUN_ESTABLISHED","ROOT_ACKED_OS_TUN","ORDINARY_ORIGINAL_CLOSED")}
                        result["app_failure_category"]=(re.findall(r"FIXTURE_FAILED=([A-Za-z]+)",app) or ["NONE"])[0]
                        log=(out/"android-root-client.log")
                        text=log.read_text(errors="replace") if log.exists() else ""
                        result["first_product_failure"] = product_status(text)
                        # Closed CI fixture only: keep fixed stage words and error
                        # types, not any endpoint, configuration or packet payload.
                        result["cold_stages"] = {
                            "physical_selected": "UNDERLAY_SELECTED" in text,
                            "private_peer_ready": "WBD_ANDROID_SYSTEM_VPN_PEER_READY" in text,
                            "synack_mss": "V4_PUBLIC_ACTUAL_PEER_SYNACK_MSS_V1" in text,
                            "native_started": "V4_ORIGINAL_GO_CLIENT_NATIVE_READY" in text,
                        }
                        result["terminal_error_tags"] = [
                            tag for tag, keyword in {
                                "ABORT": "aborted", "EOF": "EOF", "TIMEOUT": "timeout",
                                "CERTIFICATE": "certificate", "HANDSHAKE": "handshake",
                                "CANCELED": "context canceled", "BAD_NATIVE_STAGE": "bad stage",
                                "RAW_ATTACH": "attach", "ADMISSION": "admission",
                                "PEER_UID": "unexpected system TUN sender",
                            }.items() if keyword.lower() in "\n".join(text.splitlines()[-4:]).lower()
                        ]
                        result["post_auth_stages"] = [dict(phase=phase,outcome=outcome) for phase,outcome in re.findall(
                            r"V4_PUBLIC_ANDROID_POSTAUTH_STAGE role=client phase=([A-Z_]+) outcome=(begin|ok|fail)",text)][-24:]
                        result["native_attach_error"] = (re.findall(r"bind real TUN=(-?[0-9]{1,10})",text) or ["UNOBSERVED"])[-1]
                    assert business["family"]==outer
                    result["native_stop"]=business["stop"]
                    result["verified_outer_family"]=business["family"]
                    result["system_vpn_route"]=business["production_selected_app_route"]
                    result["ordinary_tcp_udp"]=business["tcp_udp"]
                    result["tuns_removed"]=business["stop"]["owned_tuns_removed"]
                    assert guest("getenforce")=="Enforcing"
        result.update(status="PASS",stage="COMPLETE")
    except (AssertionError,TypeError,OSError,RuntimeError,ValueError,subprocess.TimeoutExpired) as exc:
        result["failure_category"]=type(exc).__name__
        (output/"runner-only-error.txt").write_text(repr(exc))
        product = output/"normal-vpn/android-root-client.log"
        log = product.read_text(errors="replace") if product.exists() else ""
        result["root_listening"] = "WBD_ANDROID_SYSTEM_VPN_PEER_READY" in log
        result["normal_native_ready"] = "V4_ORIGINAL_GO_CLIENT_NATIVE_READY" in log
    finally:
        Path("system-vpn-business.json").write_text(json.dumps(result,indent=2)+"\n")
    return result["status"]!="PASS"


if __name__=="__main__":
    raise SystemExit(main())
