#!/usr/bin/env bash
# Actual systemd on the native CI host, isolated veth, no physical deployment.
set -euo pipefail
PKG="$(realpath "$1")"
T="$(mktemp -d)"
original_forward="$(cat /proc/sys/net/ipv4/ip_forward)"
namespace_args=()
business_rc=0
if [[ "${WBD_H3416_JOURNAL:-0}" == 1 ]];then namespace_args=(--namespace=+wbd-next);fi
cleanup(){
 code=$?
 set +e
 if ((code));then sudo journalctl "${namespace_args[@]}" -u wbd-next.service -n 80 --no-pager >&2;fi
 if [[ -x /usr/local/bin/wbd-next ]];then sudo /usr/local/bin/wbd-next uninstall --yes || true;fi
 if [[ "${foreign_chain:-}" == wbd3113test ]];then sudo iptables -t nat -X "$foreign_chain" 2>/dev/null || true;fi
 sudo ip link del wbd030srv 2>/dev/null || true
 if [[ -d "$T/live-business" ]];then sudo chown -R "$(id -u):$(id -g)" "$T/live-business";fi
 rm -rf "$T"
}
trap cleanup EXIT
test "$(ps -p 1 -o comm=)" = systemd
test ! -e /etc/wbd-next/server.json
sudo ip link add wbd030srv type veth peer name wbd030peer
sudo ip addr add 198.18.30.1/24 dev wbd030srv
sudo ip addr add 198.18.30.2/24 dev wbd030peer
sudo ip link set wbd030srv up
sudo ip link set wbd030peer up
cat >"$T/config.json" <<'JSON'
{"listen":"198.18.30.1:443","server-name":"wbd.example.test","raw-interface":"wbd030srv","tun-name":"wbd030tun","public-address":"example.test","users":[{"username":"alice","password":"fixture-only-plan030"}]}
JSON
chmod 0600 "$T/config.json"
"$PKG/wbd-next" --help
printf "" | "$PKG/wbd-next" >"$T/non-tty.log"
grep -q "wbd-next install" "$T/non-tty.log"
sudo "$PKG/wbd-next" install --config "$T/config.json"
sudo systemctl is-active --quiet wbd-next.service
sudo systemctl is-enabled --quiet wbd-next.service
if [[ "${WBD_H3152_DEFAULT_LAN:-0}" == 1 ]]; then
  sudo ip -4 -o addr show dev wbd030tun | grep -F '10.66.0.1/15'
  test "$(cat /proc/sys/net/ipv4/ip_forward)" = 1
  sudo iptables -S FORWARD | grep 'wbd-next-peer-forward-' | grep -F -- '-s 10.66.0.0/15 -d 10.66.0.0/15' | grep -F -- '-i wbd030tun -o wbd030tun' | grep -F -- '-j ACCEPT'
  sudo python3 - <<'PY2'
import json
d=json.load(open('/etc/wbd-next/server.json'))
assert 'tun-ipv4' not in d and 'lease-pool' not in d
PY2
  echo 'H3152_MANAGED_DEFAULT_LAN_AND_FORWARD_PASS'
fi
sudo wbd-next status --json >"$T/status.json"
sudo wbd-next clients --json >"$T/clients.json"
python3 - "$T" <<'PY'
import pathlib,json,sys
p=pathlib.Path(sys.argv[1]);s=json.loads((p/"status.json").read_text());c=json.loads((p/"clients.json").read_text())
assert s["native_ready"] and s["disk_revision"]==s["running_revision"] and s["online_devices"]==0,s
assert len(s["source_sha"])==40 and s["dormant_devices"] is None,s
assert c["state"]=="ready" and c["tun_os_mtu"]>0 and c["clients"]==[],c
PY
sudo wbd-next config check
sudo wbd-next status | grep -q "运行中"
sudo wbd-next clients | grep -q "在线设备"
sudo wbd-next logs >"$T/logs.txt"
grep -q "V4_PUBLIC_MIXED_MULTI_SERVER_READY" "$T/logs.txt"
if [[ "${WBD_H3416_JOURNAL:-0}" == 1 ]]; then
  test "$(sudo systemctl show -p LogNamespace --value wbd-next.service)" = wbd-next
  sudo grep -Fx 'LogNamespace=wbd-next' /etc/systemd/system/wbd-next.service.d/10-journal-namespace.conf
  sudo grep -Fx 'SystemMaxUse=32M' /etc/systemd/journald@wbd-next.conf.d/10-wbd-next.conf
  sudo grep -Fx 'SystemMaxFileSize=4M' /etc/systemd/journald@wbd-next.conf.d/10-wbd-next.conf
  sudo grep -Fx 'RuntimeMaxUse=8M' /etc/systemd/journald@wbd-next.conf.d/10-wbd-next.conf
  sudo journalctl --namespace=wbd-next -u wbd-next.service --no-pager -n 80 | grep -F V4_PUBLIC_MIXED_MULTI_SERVER_READY
  if sudo -n env GITHUB_ACTIONS=true RUNNER_ENVIRONMENT="$RUNNER_ENVIRONMENT" PRODUCT_SOURCE="${PRODUCT_SOURCE:-$GITHUB_SHA}" python3 -u "$GITHUB_WORKSPACE/tools/h3416_managed_journal_business.py" "$PWD/linux-plan029-public-bundle" "$T/live-business";then
    echo 'H3416_MANAGED_NAMESPACE_ACTUAL_BUSINESS_PASS'
  else
    business_rc=1
    echo 'H3416_MANAGED_NAMESPACE_ACTUAL_BUSINESS_FAILED; completing independent installed lifecycle'
  fi
fi
if [[ "${WBD_H3113_STABILITY:-0}" == 1 ]]; then
  # Exercise exactly one disposable CI systemd service. No production,
  # external peer, packet forging, or unrelated process is touched.
  test "$GITHUB_ACTIONS" = true && test "$RUNNER_ENVIRONMENT" = github-hosted
  receipt=/run/wbd-next/owned-server-network.json
  old=$(sudo systemctl show -p MainPID --value wbd-next.service)
  test "$old" -gt 1
  test "$(sudo readlink "/proc/$old/exe")" = /opt/wbd-next/wbd-v4-server
  sudo cat "$receipt" > "$T/old-owned.json"
  old_tag=$(jq -er '.Rules[]|select(.Kind=="masquerade").Tag' "$T/old-owned.json")
  old_rst=$(jq -er '.Rules[]|select(.Kind=="rst").Tag' "$T/old-owned.json")
  old_cone=$(jq -er '.Cone.ID' "$T/old-owned.json")
  old_backend=$(jq -er '.Cone.Backend' "$T/old-owned.json")
  sudo iptables -t nat -N wbd3113test
  foreign_chain=wbd3113test
  sudo iptables -t nat -S "$foreign_chain" > "$T/before-foreign"
  sudo iptables-save > "$T/abnormal-pre-rules"
  grep -F "$old_tag" "$T/abnormal-pre-rules"
  grep -F "$old_rst" "$T/abnormal-pre-rules"
  if [[ "$old_backend" == nft || "$old_backend" == nftables ]];then sudo nft list table ip "$old_cone" >/dev/null;else grep -F "$old_cone" "$T/abnormal-pre-rules";fi
  sudo kill -KILL "$old"
  new=0
  for _ in $(seq 1 28); do
    new=$(sudo systemctl show -p MainPID --value wbd-next.service)
    if [[ "$new" -gt 1 && "$new" != "$old" ]] && sudo systemctl is-active --quiet wbd-next.service;then break;fi
    sleep 1
  done
  test "$new" -gt 1 && test "$new" != "$old"
  sudo wbd-next clients --json | jq -e '.state=="ready" and .tun_os_mtu>0' >/dev/null
  sudo cat "$receipt" > "$T/new-owned.json"
  jq -en --slurpfile previous "$T/old-owned.json" --slurpfile current "$T/new-owned.json" '
    ($previous[0].Boot==$current[0].Boot) and ($previous[0].NetNS==$current[0].NetNS) and
    ($previous[0].Forward0==$current[0].Forward0) and ($previous[0].Cone.ID!=$current[0].Cone.ID)
  '
  sudo iptables-save > "$T/abnormal-post-rules"
  if grep -F -e "$old_tag" -e "$old_rst" "$T/abnormal-post-rules";then echo "old exact iptables rule survived";exit 1;fi
  if [[ "$old_backend" == nft || "$old_backend" == nftables ]];then
    if sudo nft list table ip "$old_cone" > "$T/old-cone" 2>&1;then echo 'old owned nftables table survived';exit 1;fi
    grep -F 'No such file' "$T/old-cone"
  else
    if grep -F "$old_cone" "$T/abnormal-post-rules";then echo "old exact Full Cone iptables chain survived";exit 1;fi
  fi
  sudo iptables -t nat -S "$foreign_chain" > "$T/after-foreign"
  cmp "$T/before-foreign" "$T/after-foreign"
  sudo journalctl "${namespace_args[@]}" -u wbd-next.service --no-pager -n 170 | grep -F WBD_MANAGED_SERVER_NETWORK_RECOVERED > "$T/recovery-marker"
  echo "H3113_SYSTEMD_HARD_EXIT_OWNER_RECOVERY_PASS backend=$old_backend new_pid=1 original_forwarding_semantics=1 foreign_chain_preserved=1"
fi
sudo wbd-next disable
! sudo systemctl is-enabled --quiet wbd-next.service
sudo systemctl is-active --quiet wbd-next.service
sudo wbd-next enable
sudo systemctl is-enabled --quiet wbd-next.service
sudo wbd-next config export alice --output "$T/connection.json"
sudo python3 - "$T/connection.json" <<'PY'
import json,sys
d=json.load(open(sys.argv[1]))
assert d["address"]=="example.test" and d["username"]=="alice" and len(d["route-key-hex"])==64
assert d["tls-verify-server"] is True and "BEGIN CERTIFICATE" in d["tls-ca-pem-content"]
PY
sudo sha256sum /var/lib/wbd-next/{route-key.hex,server.crt,server.key} >"$T/material.sha"
if [[ "${WBD_PLAN030_ALL_CLI:-0}" == 1 ]];then
 sudo python3 "$GITHUB_WORKSPACE/tools/plan030_cli_pty.py" "$T"
 sudo sha256sum -c "$T/material.sha"
fi
sudo wbd-next stop
sudo systemctl is-enabled --quiet wbd-next.service
! sudo ip link show wbd030tun
test "$(cat /proc/sys/net/ipv4/ip_forward)" = "$original_forward"
! sudo iptables-save | grep -E 'wbd-next-managed|wbd-v4-|wbd-next-peer-'
sudo wbd-next start
sudo wbd-next restart
sudo wbd-next status --json >"$T/after-restart.json"
python3 - "$T/config.json" "$T/changed.json" "$T/invalid.json" <<'PY'
import json,sys
d=json.load(open(sys.argv[1]))
d["listen"]="198.18.30.1:444"
if __import__("os").environ.get("WBD_H3152_DEFAULT_LAN")=="1":
 d["tun-ipv4"]="10.66.0.1/24";d["lease-pool"]="10.66.0.128/25"
json.dump(d,open(sys.argv[2],"w"))
d["listen"]="198.18.30.1:99999"
json.dump(d,open(sys.argv[3],"w"))
PY
sudo wbd-next config --file "$T/changed.json"
sudo wbd-next status --json >"$T/changed-status.json"
python3 - "$T/changed-status.json" <<'PY'
import json,sys
s=json.load(open(sys.argv[1]));assert s["disk_revision"]!=s["running_revision"]
PY
if sudo wbd-next config --file "$T/invalid.json";then echo invalid config accepted;exit 1;fi
sudo wbd-next config check
sudo wbd-next restart
sudo wbd-next clients --json >"$T/new-listen.json"
python3 - "$T/new-listen.json" <<'PY'
import json,sys
s=json.load(open(sys.argv[1]));assert s["listen"]=="198.18.30.1:444",s
PY
before_reinstall="$(sudo systemctl show -p MainPID --value wbd-next.service)"
sudo "$PKG/wbd-next" install --config "$T/config.json"
if [[ "${WBD_H3152_DEFAULT_LAN:-0}" == 1 ]]; then
  after_reinstall="$(sudo systemctl show -p MainPID --value wbd-next.service)"
  test "$after_reinstall" -gt 1 && test "$before_reinstall" != "$after_reinstall"
  sudo ip -4 -o addr show dev wbd030tun | grep -F '10.66.0.1/15'
  echo 'H3152_REINSTALL_ACTIVATES_NEW_PROCESS_PASS'
fi
sudo sha256sum -c "$T/material.sha"
sudo wbd-next clients --json >"$T/reinstall-listen.json"
cmp "$T/new-listen.json" "$T/reinstall-listen.json"
printf "no\n" | sudo wbd-next uninstall
sudo systemctl is-active --quiet wbd-next.service
if [[ "${WBD_H3416_JOURNAL:-0}" == 1 ]]; then
  # Test-only incompressible log burst comfortably above the budget.
  # Ephemeral unit in the WBD namespace, never in the default journal.
  sudo systemd-run --quiet --wait --collect --unit=wbd-next-journal-fill --property=LogNamespace=wbd-next --property=LogRateLimitIntervalSec=0 /usr/bin/python3 -c 'import os,base64
for i in range(22000):
 print("H3416-FILL-%05d:"%i+base64.b64encode(os.urandom(2800)).decode())
print("H3416_JOURNAL_TAIL")'
  sudo journalctl --namespace=wbd-next --sync
  sudo journalctl --namespace=wbd-next --no-pager --grep='^H3416_JOURNAL_TAIL$' -n 1 -o cat | grep -Fx H3416_JOURNAL_TAIL
  if sudo journalctl --namespace=wbd-next --no-pager --grep='^H3416-FILL-00000:' -n 1 -o cat | grep -q H3416-FILL-00000;then
    echo 'old journal message was not rotated';exit 1
  fi
  sudo python3 - <<'PY3'
from pathlib import Path
mid=Path("/etc/machine-id").read_text().strip()
roots=[Path("/var/log/journal")/(mid+".wbd-next"),Path("/run/log/journal")/(mid+".wbd-next")]
paths=[f for root in roots if root.exists() for f in root.glob("*.journal*") if f.is_file()]
allocated=sum(f.stat().st_blocks*512 for f in paths)
print("H3416_JOURNAL_ROTATION_PASS allocated_bytes=%d files=%d"%(allocated,len(paths)))
# Approximate journal quota, with active file/early boot allocation allowance.
assert paths and allocated<=48*1024*1024,(allocated,paths)
PY3
fi
sudo wbd-next uninstall --yes
for p in /opt/wbd-next /etc/wbd-next /var/lib/wbd-next /run/wbd-next /usr/local/bin/wbd-next /etc/systemd/system/wbd-next.service;do test ! -e "$p";done
if [[ "${WBD_H3416_JOURNAL:-0}" == 1 ]]; then
  mid="$(cat /etc/machine-id)"
  for p in /etc/systemd/system/wbd-next.service.d/10-journal-namespace.conf /etc/systemd/journald@wbd-next.conf.d/10-wbd-next.conf "/var/log/journal/$mid.wbd-next" "/run/log/journal/$mid.wbd-next" /run/systemd/journal.wbd-next;do
    sudo test ! -e "$p"
  done
  ! sudo systemctl is-active --quiet systemd-journald@wbd-next.service
  sudo systemctl is-active --quiet systemd-journald.service
  echo 'H3416_NATIVE_UNINSTALL_NAMESPACE_FILES_AND_OWNED_JOURNAL_REMOVED_PASS'
fi
test "$(cat /proc/sys/net/ipv4/ip_forward)" = "$original_forward"
! sudo iptables-save | grep -E 'wbd-next-managed|wbd-v4-|wbd-next-peer-'
sudo "$PKG/wbd-next" install --config "$T/config.json"
sudo wbd-next status --json >"$T/fresh-status.json"
if [[ "${WBD_H3416_JOURNAL:-0}" == 1 ]];then
  test "$(sudo systemctl show -p LogNamespace --value wbd-next.service)" = wbd-next
  sudo test -f /etc/systemd/system/wbd-next.service.d/10-journal-namespace.conf
  sudo test -f /etc/systemd/journald@wbd-next.conf.d/10-wbd-next.conf
fi
sudo wbd-next uninstall --yes
if [[ "${WBD_H3416_JOURNAL:-0}" == 1 ]]; then
  mid="$(cat /etc/machine-id)"
  for p in /etc/systemd/system/wbd-next.service.d/10-journal-namespace.conf /etc/systemd/journald@wbd-next.conf.d/10-wbd-next.conf "/var/log/journal/$mid.wbd-next" "/run/log/journal/$mid.wbd-next" /run/systemd/journal.wbd-next;do
    sudo test ! -e "$p"
  done
  ! sudo systemctl is-active --quiet systemd-journald@wbd-next.service
  sudo systemctl is-active --quiet systemd-journald.service
  echo 'H3416_NATIVE_UNINSTALL_NAMESPACE_FILES_AND_OWNED_JOURNAL_REMOVED_PASS'
fi

echo "PLAN030_NATIVE_SYSTEMD_INSTALL_READY_CONFIG_STOP_REINSTALL_UNINSTALL_PASS"
test "$business_rc" -eq 0
