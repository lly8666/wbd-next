"""Actual one-session H3452 runner using original H3440 peer and H3450 witness."""
import argparse,json,os,pathlib,sys
ROOT=pathlib.Path(__file__).resolve().parents[2]
for d in ("tools","tools/android16-original-peer-fixture","tools/android16-ordinary-business-harness"):sys.path.insert(0,str(ROOT/d))
from peer_fixture import stock_network,original_peer,PRODUCT
from harness import verify_native_owner_stop
from launcher import integrate_real_session
def main():
    ap=argparse.ArgumentParser()
    for key in ("out","bundle","apk","manifest","shizuku","business"):ap.add_argument("--"+key,type=pathlib.Path,required=True)
    a=ap.parse_args();out=a.out.resolve();out.mkdir(exist_ok=True,parents=True)
    assert os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("RUNNER_ENVIRONMENT")=="github-hosted" and os.environ.get("GITHUB_REF")=="refs/heads/experiment/h3452-android16-product-host"
    result={"source_sha":os.environ["GITHUB_SHA"],"server_source":PRODUCT,"scope":"private isolated stock Android16 actual Normal Off initial gate","hol":"NOT_RUN"}
    try:
        with stock_network(out,result,True):
            with original_peer(out,a.bundle,result) as session:
                result["actual_business"]=integrate_real_session(session,a.apk,a.manifest,a.shizuku,a.business)
            result["original_owner_stop"]=verify_native_owner_stop(out/"h3452-host/client-native.log",out/"linux-server.log")
        result["verdict"]="PASS_ACTUAL_ROOTLESS_NORMAL_OFF_PRIVATE_BUSINESS_STOP"
    except Exception as e:result["error"]=str(e);raise
    finally:(out/"h3452-result.json").write_text(json.dumps(result,indent=2)+"\n");print(json.dumps(result,indent=2))
if __name__=="__main__":main()
