"""H2800 isolated veth TX-only AF_XDP native capability, not product perf."""
import json
import pathlib
import socket
import struct
import subprocess
import sys

N = 128
OUT = pathlib.Path("artifacts/xsk-tx")
A, B = "m0-xsk-a", "m0-xsk-b"

def cmd(*args):
    return subprocess.run(args, check=True, text=True, stdout=subprocess.PIPE).stdout

def receiver():
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.bind(("192.0.2.2", 5403))
    s.settimeout(5)
    print("READY", flush=True)
    ids = []
    try:
        while len(ids) < N:
            data, peer = s.recvfrom(2048)
            if peer != ("192.0.2.1", 5402) or len(data) != 22 or data[4:] != b"Z"*18:
                raise ValueError((peer, data.hex()))
            ids.append(struct.unpack("!I", data[:4])[0])
    except TimeoutError:
        pass
    print(json.dumps({"received": len(ids), "ids": ids,
                      "exact": sorted(ids) == list(range(N))}), flush=True)

def main():
    OUT.mkdir(parents=True, exist_ok=True)
    cmd("ip","netns","add",A)
    try:
        cmd("ip","netns","add",B)
        cmd("ip","link","add","xsk0","type","veth","peer","name","xsk1")
        cmd("ip","link","set","xsk0","netns",A)
        cmd("ip","link","set","xsk1","netns",B)
        for ns, dev, mac, ip in [(A,"xsk0","02:00:00:00:00:01","192.0.2.1/24"),
                                 (B,"xsk1","02:00:00:00:00:02","192.0.2.2/24")]:
            cmd("ip","-n",ns,"link","set",dev,"address",mac)
            cmd("ip","-n",ns,"addr","add",ip,"dev",dev)
            cmd("ip","-n",ns,"link","set",dev,"up")
        (OUT/"driver.txt").write_text(cmd("ip","netns","exec",A,"ethtool","-i","xsk0"))
        results={}
        for mode in ("copy","zerocopy"):
            with subprocess.Popen(["ip","netns","exec",B,sys.executable,__file__,"receiver"],
                                  stdout=subprocess.PIPE, text=True) as rx:
                if rx.stdout.readline().strip() != "READY":
                    raise RuntimeError("receiver not ready")
                tx=subprocess.run(["ip","netns","exec",A,"./xsk-tx-probe","xsk0",mode],
                                  capture_output=True,text=True,timeout=15)
                rest,_=rx.communicate(timeout=10)
                app=json.loads(rest)
                results[mode]={"tx_rc":tx.returncode,"tx_stdout":tx.stdout,
                               "tx_stderr":tx.stderr,"receiver":app,
                               "functional_exact":tx.returncode==0 and rx.returncode==0 and app["exact"]}
                print(mode,results[mode],flush=True)
        (OUT/"result.json").write_text(json.dumps(results,indent=2)+"\n")
        # Explicit zero-copy bind rejection is a capability result, not a pass.
        if not results["copy"]["functional_exact"]:
            raise SystemExit("copy mode not qualified")
        if results["zerocopy"]["tx_rc"] != 77 and not results["zerocopy"]["functional_exact"]:
            raise SystemExit("zero-copy failed after bind or initialization")
    finally:
        subprocess.run(["ip","netns","del",A])
        subprocess.run(["ip","netns","del",B])

if __name__=="__main__":
    receiver() if len(sys.argv)>1 else main()
