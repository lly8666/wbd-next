"""Exact H3288 Normal hosted fixture overlay, H3298 one ordinary UP arm."""
import os
import subprocess
from pathlib import Path

OLD="57c1b48b8f6cd710304b32d203a4b2549cc387ac"
SOURCE="0be845f30a2a7ad0a0badbfdd8efd096e8a922f6"
BRANCH="refs/heads/experiment/m0-h3298-uplink-fair"
assert os.environ["GITHUB_ACTIONS"]=="true" and os.environ["RUNNER_ENVIRONMENT"]=="github-hosted"
assert os.environ["GITHUB_REF"]==BRANCH and os.environ["GITHUB_WORKFLOW"]=="H3298 Windows ordinary UP baseline"
assert all(os.environ[k]==SOURCE for k in ("PRODUCT_SOURCE","WIN_PRODUCT_SOURCE","LINUX_BINARY_SRC","WBD_WL_BINARY_SOURCE"))
assert os.environ["WBD_OUTER_QOS_REPLAY"]==os.environ["GITHUB_RUN_ID"]
assert os.environ["WBD_WL_PUBLIC_MODE"]=="fixed" and os.environ["WBD_PACKET_SCHEDULER"]=="flow-fair"

def git(*args):
    return subprocess.check_output(["git",*args]).decode("utf-8")

def patch(s,old,new,n=1):
    assert s.count(old)==n, (old[:100],s.count(old),n)
    return s.replace(old,new)

def read(name):
    return git("show",OLD+":tools/"+name)

def write(name,s):
    Path("tools",name).write_text(s,encoding="utf-8",newline="\n")

# Only the fixture is overlaid; Win/native artifacts come from exact
# product SHA and do not compile from this checkout.
branch_old="refs/heads/experiment/h3288-win-voice-baseline"
source_old="3f55da5a1a6f9b73e65ae6e6cf38f9aefeec72f1"
s=read("m0_outer_win_starvation.py")
s=patch(s,source_old,SOURCE)
s=patch(s,branch_old,BRANCH)
s=patch(s,'POLICIES = ("small-strict",)','POLICIES = ("flow-fair",)')
s=patch(s,'VOICE={"voice50":(45931,50),"voice100":(45932,100),"direct":(45933,5)}','VOICE={"voice_small":(45931,100),"voice_large":(45932,100),"direct":(45933,5)}')
s=patch(s,'UDP={"small":(45921,128,12000 if mode=="fixed" else 24000,32 if mode=="fixed" else 64),"bulk":(45922,1152,2000,8)}','UDP={"small":(45921,128,6000,16),"small2":(45924,128,6000,16),"bulk":(45922,1152,2000,8)}')
# TCP uses 45923..45926, so assign the second UDP flow another port
# for clearer application provenance even though protocol differs.
s=patch(s,'(45924,128,6000,16)','(45927,128,6000,16)')
s=patch(s,'assert mode in ("normal","fixed"),mode','assert mode=="fixed",mode')
s=patch(s,'exact original small-strict Windows uplink underlay-controlled voice pilot','one ordinary flow-fair Windows Fixed6 uplink pressure baseline')
s=patch(s,'"WBD_OUTER_QOS_REPLAY": "51958589726"','"WBD_OUTER_QOS_REPLAY": env["GITHUB_RUN_ID"]')
s=patch(s,'assert env.get("WBD_WL_PUBLIC_MODE") in ("normal","fixed")','assert env.get("WBD_WL_PUBLIC_MODE")=="fixed"')
s=patch(s,'port,rate=VOICE[flow]; tx=role=="client"','port,rate=VOICE[flow]; tx=role=="client"; size=1152 if flow=="voice_large" else 128')
s=patch(s,'bytes(128-hdr.size)','bytes(size-hdr.size)')
s=patch(s,'sock.send(packet(i))==128','sock.send(packet(i))==size')
s=patch(s,'len(data)!=128','len(data)!=size')
s=patch(s,'sock.sendto(data,peer)==128','sock.sendto(data,peer)==size')
s=patch(s,'gate=stamp,port=port,rate=rate,accepted=accepted','gate=stamp,port=port,rate=rate,payload_bytes=size,accepted=accepted')
s=patch(s,'return dict(rate=rate,phases=phases','return dict(rate=rate,payload_bytes=a["payload_bytes"],phases=phases')
# Endpoint integrity is mandatory. Real loss/under-offer is evidence, not
# a test error merely because the high-load receiver accepted zero.
s=patch(s,'all(row[f]["phases"]["pressure"]["accepted"]>0 and row[f]["phases"]["pressure"]["received"]>0 for f in VOICE)','all(row[f]["phases"]["pressure"]["accepted"]>0 for f in VOICE)')
s=patch(s,'assert moved>=2*turns and bool(moved)==bool(turns)','assert turns==moved==0, (turns,moved)')
s=patch(s,'WBD_M0_ARCH_L4_STOP","WBD_WINDOWS_NATIVE_DISCONNECTED','WBD_M0_ARCH_L4_STOP","WBD_M0_RAW_RX_PACKET_STATS","WBD_WINDOWS_NATIVE_DISCONNECTED')
s=patch(s,'WBD_M0_ARCH_L4_STOP",\n              "WBD_M0_ARCH_WIN_OWNER"','WBD_M0_ARCH_L4_STOP","WBD_M0_RAW_RX_PACKET_STATS",\n              "WBD_M0_ARCH_WIN_OWNER"')
# Save safely allowlisted actual source/driver/receipt fields, not secrets.
s=patch(s,'work["short_business"]=report["outer_app"]','work["short_business"]=report["outer_app"]\n    dump(dest/"actual-product-receipt.json",{k:report[k] for k in ("source","product_binary_source","linux_binary_source","mode_public","windows_client_qos","stop","plan027a_windows_os_inner_mtu_verified")})')
s=patch(s,"H3288_WIN_VOICE_ARM","H3298_WIN_FLOWFAIR_ARM")
s=patch(s,"H3288_WIN_VOICE_BASELINE","H3298_WIN_FLOWFAIR_BASELINE")
write("m0_outer_win_starvation.py",s)
s=read("m0_wl_public_normal_e2e.py")
s=patch(s,branch_old,BRANCH,2)
s=patch(s,source_old,SOURCE,2)
# Actual server receive statistics, no new diagnostic code. Explicitly
# retain original Linux remote source A0/B0/D0; source under test is Win.
s=patch(s,' WBD_WL_RX_TUPLE_DIAG=1"+egress_diag',' WBD_WL_RX_TUPLE_DIAG=1 WBD_H3296_FAIR_ADMISSION=0 WBD_H3297_FAIR_ELASTIC_SERVICE=0 WBD_H3288_SPARSE_ISOLATION=0 WBD_H3296_QUEUE_AGE=0 WBD_M0_RX_PACKET_STATS=1"+egress_diag')
write("m0_wl_public_normal_e2e.py",s)
s=read("m0_outer_windows.ps1")
s=patch(s,branch_old,BRANCH)
s=patch(s,source_old,SOURCE)
s=patch(s,"$env:WBD_OUTER_QOS_REPLAY -eq '51958589726'","$env:WBD_OUTER_QOS_REPLAY -eq $env:GITHUB_RUN_ID")
write("m0_outer_windows.ps1",s)
print("H3298 exact historical Normal fixture overlay ready; one flow-fair baseline")
