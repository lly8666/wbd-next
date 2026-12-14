#!/usr/bin/env bash
# PLAN028 original Go TLS: two independent accounts, one server port,
# one real Rust kernel TUN reader, A then A+B then B, both real native Stop.
set -euo pipefail
ROOT="$(realpath "$1")"
test -x "$ROOT/wbd-v4-client" && test -x "$ROOT/wbd-v4-server"
test -s "$ROOT/libwbd_engine.so" && test -c /dev/net/tun
: "$GITHUB_RUN_ID" "$GITHUB_WORKSPACE" "$RUNNER_TEMP"
TAG="$(printf %s "$GITHUB_RUN_ID" | tail -c 7)"
NSS="wbdsv$TAG"; NSA="wbdca$TAG"; NSB="wbdcb$TAG"; NSR="wbdcr$TAG"; NSD="wbdcd$TAG"
BR="wbdb$TAG"; RS="wbdrs$TAG"; RA="wbdra$TAG"; RB="wbdrb$TAG"; RR="wbdrp$TAG"; RD="wbdrd$TAG"
TMP="$RUNNER_TEMP/wbd-plan028-$GITHUB_RUN_ID"
ART="$GITHUB_WORKSPACE/fixed-kernel-result"
mkdir -m 0700 -p "$TMP" "$ART"
S_PID=''; A_PID=''; B_PID=''; R_PID=''; D_PID=''; ECHO_PID=''
cleanup(){
  local result=$?
  set +e
  if [[ "$result" != 0 ]];then
    echo "PLAN028_REAL_MULTI_NATIVE_FAIL_EXIT result=$result" >&2
    for file in server.log A.log B.log R.log D.log echo.log A-only.log A-plus-B.log B-plus-A.log A-three.log B-three.log D-three.log R-handover.log B-survive-R.log D-survive-R.log B-only.log;do
      if [[ -f "$TMP/$file" ]];then
        echo "=== $file failure scope ===" >&2
        tail -45 "$TMP/$file" | sed -E 's/(password|secret|route-key|credential)[=:][^ ]+/\\1=[REDACTED]/Ig' >&2
      fi
    done
  fi
  for p in "$S_PID" "$A_PID" "$B_PID" "$R_PID" "$D_PID" "$ECHO_PID";do
    if [[ -n "$p" ]];then sudo -n kill -TERM "$p" 2>/dev/null || true;fi
  done
  for dev in "$RS" "$RA" "$RB" "$RR" "$RD" "$BR";do sudo -n ip link del "$dev" 2>/dev/null || true;done
  for ns in "$NSS" "$NSA" "$NSB" "$NSR" "$NSD";do sudo -n ip netns del "$ns" 2>/dev/null || true;done
  # Preserve complete product/echo logs (not test credentials or key files).
  for file in "$TMP"/*.log;do
    if [[ -f "$file" && "$(basename "$file")" != cert-create.log ]];then
      sed -E 's/(password|secret|route-key|credential)[=:][^ ]+/\\1=[REDACTED]/Ig' "$file" >"$ART/$(basename "$file")" || true
    fi
  done
  rm -rf "$TMP"
}
trap cleanup EXIT
for ns in "$NSS" "$NSA" "$NSB" "$NSR" "$NSD";do
  sudo -n ip netns add "$ns"
  sudo -n ip -n "$ns" link set lo up
done
sudo -n ip link add "$BR" type bridge
sudo -n ip link set "$BR" up
for def in "$RS wbdvs0 $NSS 10.25.0.1/24" \
           "$RA wbdva0 $NSA 10.25.0.2/24" \
           "$RB wbdvb0 $NSB 10.25.0.3/24" \
           "$RR wbdvr0 $NSR 10.25.0.4/24" \
           "$RD wbdvd0 $NSD 10.25.0.5/24"; do
  read -r host peer ns cidr <<<"$def"
  sudo -n ip link add "$host" type veth peer name "$peer"
  sudo -n ip link set "$host" master "$BR"
  sudo -n ip link set "$host" up
  sudo -n ip link set "$peer" netns "$ns"
  sudo -n ip -n "$ns" addr add "$cidr" dev "$peer"
  sudo -n ip -n "$ns" link set "$peer" up
  sudo -n ip netns exec "$ns" iptables -A OUTPUT -p tcp --tcp-flags RST RST -j DROP
done
openssl req -x509 -newkey rsa:2048 -sha256 -days 1 -nodes \
  -keyout "$TMP/key.pem" -out "$TMP/cert.pem" \
  -subj '/CN=wbd-v4.example.test' -addext 'subjectAltName=DNS:wbd-v4.example.test' \
  >"$TMP/cert-create.log" 2>&1
cat >"$TMP/users.json" <<'JSON'
{"alice":"auth-alice-original-20261103","bob":"auth-bob-original-20261103"}
JSON
chmod 0600 "$TMP/users.json" "$TMP/key.pem"
env LD_LIBRARY_PATH="$ROOT" "$ROOT/wbd-v4-server" --init-route-key-file "$TMP/route-key.hex"
test "$(stat -c %a "$TMP/route-key.hex")" = 600
sudo -n ip netns exec "$NSS" bash -c "
  echo \$\$ > '$TMP/s.pid'
  exec env LD_LIBRARY_PATH='$ROOT' '$ROOT/wbd-v4-server' \
    --raw-interface wbdvs0 --local-ip 10.25.0.1 --local-port 443 \
    --tun-name wbdvs4 --tun-ipv4 10.66.0.1/24 \
    --server-name wbd-v4.example.test --route-key-hex-file '$TMP/route-key.hex' \
    --users-file '$TMP/users.json' --lease-pool 10.66.0.128/25 \
    --tls-cert '$TMP/cert.pem' --tls-key '$TMP/key.pem' --mode normal
" >"$TMP/server.log" 2>&1 &
S_PID=$!
for _ in {1..40};do
  if grep -Eq 'V4_PUBLIC_MULTI_SERVER_READY role=server port=443 cold_association_slots=(32 native_owner_slots=16|64 native_owner_slots=32) shared_rust_tun=1' "$TMP/server.log";then break;fi
  sleep .25
done
grep -Eq 'V4_PUBLIC_MULTI_SERVER_READY role=server port=443 cold_association_slots=(32 native_owner_slots=16|64 native_owner_slots=32) shared_rust_tun=1' "$TMP/server.log" || {
  tail -40 "$TMP/server.log" >&2; exit 1;
}
sudo -n ip netns exec "$NSS" python3 -u -c '
import socket
s=socket.socket(socket.AF_INET,socket.SOCK_DGRAM)
s.bind(("10.66.0.1",45901));s.settimeout(40)
try:
    for _ in range(90):
        msg,src=s.recvfrom(4096)
        assert msg.startswith(b"WBD_PLAN028_REAL_APP/")
        s.sendto(b"WBD_PLAN028_REAL_ECHO/"+msg,src)
finally:s.close()
' >"$TMP/echo.log" 2>&1 &
ECHO_PID=$!
start_client(){
  local ns="$1" raw="$2" ip="$3" tun="$4" port="$5" user="$6" pass="$7" key="$8" logfile="$9"
  shift 9
  local pidfile="$1"
  sudo -n ip netns exec "$ns" bash -c "
    echo \$\$ > '$pidfile'
    exec env LD_LIBRARY_PATH='$ROOT' '$ROOT/wbd-v4-client' \
      --raw-interface '$raw' --local-ip '$ip' --local-port '$port' \
      --peer-ip 10.25.0.1 --peer-port 443 --tun-name '$tun' \
      --server-name wbd-v4.example.test --route-key-hex-file '$TMP/route-key.hex' --tls-ca-pem '$TMP/cert.pem' \
      --username '$user' --password '$pass' \
      --auto-ip --installation-id-file '$key' --mode normal
  " >"$logfile" 2>&1 &
}
get_auto_ip(){
  python3 - "$1" <<'PY'
import pathlib,re,ipaddress,sys
text=pathlib.Path(sys.argv[1]).read_text()
v=re.findall(r'V4_PUBLIC_LEASE_APPLIED role=client source=original_authenticated_TLS os_readback=(10\.66\.0\.[0-9]+)/32',text)
assert len(v)==1,v
assert ipaddress.ip_address(v[0]) in ipaddress.ip_network("10.66.0.128/25")
print(v[0])
PY
}
await_client(){
  local file="$1" active="$2"
  for _ in {1..80};do
    if grep -q 'V4_ORIGINAL_GO_CLIENT_NATIVE_READY' "$file" &&
       [[ "$(grep -c 'V4_PUBLIC_MULTI_SESSION_READY role=server' "$TMP/server.log" || true)" -ge "$active" ]];then
      return 0
    fi
    sleep .25
  done
  echo 'PLAN028 original Go TLS/Rust per-client not ready' >&2
  tail -50 "$file" "$TMP/server.log" >&2
  return 1
}
echo_udp(){
  local ns="$1" src="$2" label="$3" count="$4" output="$5"
  sudo -n ip netns exec "$ns" env WBD_SRC="$src" WBD_LABEL="$label" WBD_COUNT="$count" python3 -u -c '
import os,socket
ip=os.environ["WBD_SRC"];label=os.environ["WBD_LABEL"];count=int(os.environ["WBD_COUNT"])
s=socket.socket(socket.AF_INET,socket.SOCK_DGRAM);s.bind((ip,0));s.settimeout(8)
try:
    for n in range(count):
        msg=b"WBD_PLAN028_REAL_APP/"+label.encode()+b"/"+str(n).encode()
        assert s.sendto(msg,("10.66.0.1",45901))==len(msg)
        data,src=s.recvfrom(4096)
        assert data==b"WBD_PLAN028_REAL_ECHO/"+msg and src[0]=="10.66.0.1",(label,n,data,src)
    print("M0_PLAN028_REAL_APP_ECHO_OK label=%s delivered=%d"%(label,count),flush=True)
finally:s.close()
' >"$output" 2>&1
}
start_client "$NSA" wbdva0 10.25.0.2 wbdva4 41031 alice auth-alice-original-20261103 "$TMP/install-A" "$TMP/A.log" "$TMP/a.pid"
A_PID=$!
await_client "$TMP/A.log" 1
IPA="$(get_auto_ip "$TMP/A.log")"
sudo -n ip -n "$NSA" route replace 10.66.0.1/32 dev wbdva4
echo_udp "$NSA" "$IPA" "A_ONLY" 5 "$TMP/A-only.log"
start_client "$NSB" wbdvb0 10.25.0.3 wbdvb4 42031 bob auth-bob-original-20261103 "$TMP/install-B" "$TMP/B.log" "$TMP/b.pid"
B_PID=$!
await_client "$TMP/B.log" 2
IPB="$(get_auto_ip "$TMP/B.log")"
[[ "$IPA" != "$IPB" ]] || { echo 'two original protected accounts got same /32' >&2;exit 1; }
sudo -n ip -n "$NSB" route replace 10.66.0.1/32 dev wbdvb4
echo_udp "$NSA" "$IPA" "A_PLUS_B_A" 12 "$TMP/A-plus-B.log" &
P_A=$!
echo_udp "$NSB" "$IPB" "A_PLUS_B_B" 12 "$TMP/B-plus-A.log" &
P_B=$!
wait "$P_A"
wait "$P_B"
# THIRD independent installation, but Alice owns two installations while
# Bob owns one. All THREE genuine original-Go TLS /32 owners must coexist
# inside one server and ONE Rust kernel TUN reader; never share an M1 queue.
start_client "$NSD" wbdvd0 10.25.0.5 wbdvd4 44031 alice auth-alice-original-20261103 "$TMP/install-D" "$TMP/D.log" "$TMP/d.pid"
D_PID=$!
await_client "$TMP/D.log" 3
IPD="$(get_auto_ip "$TMP/D.log")"
[[ "$IPD" != "$IPA" && "$IPD" != "$IPB" ]] || {
  echo "same-account separate installation or separate account got a duplicate /32" >&2
  exit 1
}
sudo -n ip -n "$NSD" route replace 10.66.0.1/32 dev wbdvd4
echo_udp "$NSA" "$IPA" "ALICE_OLD_INSTALL_3DEVICES" 6 "$TMP/A-three.log" &
P_A3=$!
echo_udp "$NSB" "$IPB" "BOB_ACCOUNT_3DEVICES" 6 "$TMP/B-three.log" &
P_B3=$!
echo_udp "$NSD" "$IPD" "ALICE_SECOND_INSTALLATION_3DEVICES" 6 "$TMP/D-three.log" &
P_D3=$!
wait "$P_A3"
wait "$P_B3"
wait "$P_D3"
# A is still LIVE. A fresh authenticated Go TLS client in another real
# netns uses the SAME installation identity and a NEW underlay five-tuple.
# Server must grant one generation overlap, retain its logical epoch and
# lease /32, publish the new Rust owner only after M4 starts and then Stop A.
sudo -n kill -0 "$(cat "$TMP/a.pid")"
start_client "$NSR" wbdvr0 10.25.0.4 wbdvr4 43031 alice auth-alice-original-20261103 "$TMP/install-A" "$TMP/R.log" "$TMP/r.pid"
R_PID=$!
await_client "$TMP/R.log" 4
IPR="$(get_auto_ip "$TMP/R.log")"
[[ "$IPR" == "$IPA" ]] || { echo "same authenticated installation lost original /32" >&2;exit 1; }
sudo -n ip -n "$NSR" route replace 10.66.0.1/32 dev wbdvr4
echo_udp "$NSR" "$IPR" "ALICE_NEW_GENERATION" 6 "$TMP/R-handover.log" &
P_R=$!
echo_udp "$NSB" "$IPB" "BOB_SURVIVES_ALICE_RECONNECT" 6 "$TMP/B-survive-R.log" &
P_BS=$!
echo_udp "$NSD" "$IPD" "ALICE_SECOND_INSTALL_SURVIVES_TAKEOVER" 6 "$TMP/D-survive-R.log" &
P_DS=$!
wait "$P_R"
wait "$P_BS"
wait "$P_DS"
# The original product intentionally keeps the old RX alive for its
# scheduled retirement. Observe that actual schedule, not an old 12s oracle.
retire_ms="$(sed -nE 's/.*V4_PUBLIC_MULTI_OLD_RETIRE_SCHEDULED .*old_client_port=41031 new_client_port=43031 delay_ms=([0-9]+).*/\1/p' "$TMP/server.log" | tail -1)"
[[ "$retire_ms" =~ ^[0-9]+$ ]]
echo "WBD_H2867_RETIRE_EXPECTED delay_ms=$retire_ms"
for ((n=0;n<(retire_ms+5000+249)/250;n++));do
  if grep -q 'V4_PUBLIC_MULTI_NATIVE_STOP_DRAINED reason=same-protected-normal-grace-expired remaining=3' "$TMP/server.log";then break;fi
  sleep .25
done
grep -q 'V4_PUBLIC_MULTI_NATIVE_STOP_DRAINED reason=same-protected-normal-grace-expired remaining=3' "$TMP/server.log"
sudo -n kill -TERM "$(cat "$TMP/a.pid")"
for _ in {1..48};do
  if ! sudo -n kill -0 "$(cat "$TMP/a.pid")" 2>/dev/null;then break;fi
  sleep .25
done
if sudo -n kill -0 "$(cat "$TMP/a.pid")" 2>/dev/null;then
  echo 'PLAN028 client A original Rust Stop incomplete' >&2;exit 1
fi
grep -q 'V4_PUBLIC_NATIVE_STOP_DRAINED role=client' "$TMP/A.log"
sudo -n kill -TERM "$(cat "$TMP/r.pid")"
for _ in {1..48};do
  if ! sudo -n kill -0 "$(cat "$TMP/r.pid")" 2>/dev/null;then break;fi
  sleep .25
done
if sudo -n kill -0 "$(cat "$TMP/r.pid")" 2>/dev/null;then
  echo 'PLAN028 replacement Alice native Rust Stop incomplete' >&2;exit 1
fi
grep -q 'V4_PUBLIC_NATIVE_STOP_DRAINED role=client' "$TMP/R.log"
sudo -n kill -TERM "$(cat "$TMP/d.pid")"
for _ in {1..48};do
  if ! sudo -n kill -0 "$(cat "$TMP/d.pid")" 2>/dev/null;then break;fi
  sleep .25
done
if sudo -n kill -0 "$(cat "$TMP/d.pid")" 2>/dev/null;then
  echo 'PLAN028 independent Alice installation native Rust Stop incomplete' >&2;exit 1
fi
grep -q 'V4_PUBLIC_NATIVE_STOP_DRAINED role=client' "$TMP/D.log"
echo_udp "$NSB" "$IPB" "B_ONLY_AFTER_A_STOP" 5 "$TMP/B-only.log"
sudo -n kill -TERM "$(cat "$TMP/b.pid")"
sudo -n kill -TERM "$(cat "$TMP/s.pid")"
for _ in {1..48};do
  if ! sudo -n kill -0 "$(cat "$TMP/b.pid")" 2>/dev/null &&
     ! sudo -n kill -0 "$(cat "$TMP/s.pid")" 2>/dev/null;then break;fi
  sleep .25
done
if sudo -n kill -0 "$(cat "$TMP/b.pid")" 2>/dev/null ||
   sudo -n kill -0 "$(cat "$TMP/s.pid")" 2>/dev/null;then
  echo 'PLAN028 B/server native Stop incomplete' >&2;exit 1
fi
grep -q 'V4_PUBLIC_NATIVE_STOP_DRAINED role=client' "$TMP/B.log"
grep -q 'V4_PUBLIC_SHARED_TUN_STOP_DRAINED role=server' "$TMP/server.log"
# A/R are two TLS generations of one installation, Bob and Alice-D are
# siblings. Every REAL client process now owns ONE Rust TUN reader joined
# AFTER its own M1/M4 generation native Stop; never a competing per-lane
# destructive TUN reader even when the same device reauthenticates.
for role in A B D R;do
  grep -q 'V4_PUBLIC_SHARED_TUN_READER_READY role=client auto_lease=1 owner=rust_single_kernel_reader' "$TMP/$role.log"
  grep -q 'V4_PUBLIC_SHARED_TUN_STOP_DRAINED role=client' "$TMP/$role.log"
done
python3 - "$TMP/server.log" <<'PY'
import pathlib,re,sys
t=pathlib.Path(sys.argv[1]).read_text()
assert t.count('V4_PUBLIC_MULTI_SESSION_READY role=server')>=4
assert t.count('V4_PUBLIC_MULTI_NATIVE_STOP_DRAINED reason=same-protected-normal-grace-expired remaining=3')==1
assert t.count('V4_PUBLIC_MULTI_NATIVE_STOP_DRAINED reason=server-close')>=3
m=re.findall(r'V4_PUBLIC_SHARED_TUN_STOP generation=(\d+) routed=(\d+) unrouted=(\d+) backpressure=(\d+) reader_joined=1',t)
assert len(m)==1,m
generation,routed,unrouted,backpressure=map(int,m[0])
assert generation>0 and routed>=70,(generation,routed,unrouted,backpressure)
print("M0_PLAN028_REAL_TWO_ACCOUNT_SAME_SERVER_PORT_SHARED_RUST_TUN_PASS original_tls_sessions=4 distinct_auto_leases=3 server_port=443 A=5 overlap_A=12 overlap_B=12 triple_A=6 triple_B=6 triple_D=6 alice_new_generation=6 bob_while_alice_reauth=6 alice_sibling_while_reauth=6 B_after_A_Stop=5 routed=%d unrouted=%d backpressure=%d native_stop=1"%(routed,unrouted,backpressure),flush=True)
print("M0_PLAN028_REAL_THREE_DEVICE_SAME_ACCOUNT_TWO_INSTALLATIONS_ANOTHER_ACCOUNT_ONE_PORT_NATIVE_PASS protected_tls_sessions=4 distinct_installations=3 distinct_lease32=3 live_devices=3 server_port=443 shared_tun_single_reader=1 total_real_udp=70 exact_generation_Stop=1",flush=True)
print("M0_PLAN028_REAL_SAME_INSTALL_ZERO_EPOCH_NATIVE_A_TO_AB_TO_B_PASS same_verified_lease=1 fresh_original_go_tls=1 new_rust_owner=1 old_exact_Stop=1 other_account_delivered=1",flush=True)
PY
for pair in "A-only A_ONLY 5" "A-plus-B A_PLUS_B_A 12" "B-plus-A A_PLUS_B_B 12" "A-three ALICE_OLD_INSTALL_3DEVICES 6" "B-three BOB_ACCOUNT_3DEVICES 6" "D-three ALICE_SECOND_INSTALLATION_3DEVICES 6" "R-handover ALICE_NEW_GENERATION 6" "B-survive-R BOB_SURVIVES_ALICE_RECONNECT 6" "D-survive-R ALICE_SECOND_INSTALL_SURVIVES_TAKEOVER 6" "B-only B_ONLY_AFTER_A_STOP 5";do
  read -r file label count <<<"$pair"
  grep -q "M0_PLAN028_REAL_APP_ECHO_OK label=$label delivered=$count" "$TMP/$file.log"
done
echo 'M0_PLAN028_REAL_GO_TLS_TWO_ACCOUNTS_ONE_PORT_MULTIDEVICE_NATIVE_STOP_PASS'

python3 - "$TMP/server.log" "$TMP/A.log" "$TMP/B.log" "$TMP/D.log" "$TMP/R.log" <<'PY'
import pathlib,re,sys
for i,path in enumerate(sys.argv[1:]):
    text=pathlib.Path(path).read_text()
    bindings=re.findall(r'WBD_M0_ARCH_L4 active=1 .*?peer=([0-9.]+) routed=1',text)
    assert bindings,(path,"missing genuine L4 route binding")
    opens=re.findall(r'WBD_M0_L4_RING_OPEN ',text)
    stops=[dict(re.findall(r'(\w+)=(\d+)',l)) for l in text.splitlines() if "WBD_M0_ARCH_L4_STOP " in l]
    assert len(opens)==len(stops)==1,(path,opens,stops)
    assert all(int(x["published"])>0 and x["published"]==x["completed"] and x["pending"]=="0" for x in stops),stops
    if i==0:assert set(bindings)=={"10.25.0.2","10.25.0.3","10.25.0.4","10.25.0.5"},bindings
    print("WBD_H2864_MULTIPEER_RING",pathlib.Path(path).name,sorted(set(bindings)),stops,flush=True)
PY
