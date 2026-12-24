#!/usr/bin/env bash
# Dedicated disposable CHR VM, ordinary container import and lifecycle only.
set -euo pipefail
name=ros-container-preflight
out="$PWD/ros-preflight-evidence"
mkdir -p "$out"
work=$(mktemp -d)
started=0
http_pid=
export NO_COLOR=1 QUICKCHR_NO_PROMPT=1
ros(){ quickchr exec "$name" -- "$1"; }
cleanup(){
  rc=$?
  trap - EXIT
  set +e
  if [ "$started" = 1 ]; then
    ros '/container/print detail' >"$out/chr-container-final.txt" 2>&1
    ros '/log/print where topics~"container"' >"$out/chr-container-log-final.txt" 2>&1
    quickchr stop "$name" >"$out/chr-stop.txt" 2>&1
  fi
  if [ -n "$http_pid" ]; then kill "$http_pid" 2>/dev/null || :; fi
  rm -rf "$work"
  echo "result_exit=$rc" >"$out/chr-result.txt"
  exit "$rc"
}
trap cleanup EXIT
quickchr start --name "$name" --version 7.24.7 --arch x86 --cpu 2 --mem 2048 --boot-size 4G --add-network user --add-package container --device-mode-enable container --secure-login --timeout-extra 120
started=1
ros '/system/resource/print' >"$out/chr-resource.txt"
ros '/system/package/print' >"$out/chr-packages.txt"
ros '/system/license/print' >"$out/chr-license.txt"
ros '/system/device-mode/print' >"$out/chr-device-mode.txt"
# An isolated virtual container NIC. No router uplink bridge, forwarding,
# NAT, packet filter, or physical host network configuration.
ros '/interface/bridge/add name=preflight-private'
ros '/interface/veth/add name=preflight-veth address=172.31.253.2/24 gateway=172.31.253.1'
ros '/interface/bridge/port/add bridge=preflight-private interface=preflight-veth'
ros '/ip/address/add address=172.31.253.1/24 interface=preflight-private'
mkdir "$work/http"
docker save ros-preflight-chr | gzip -1 >"$work/http/preflight.tar.gz"
python3 -m http.server 18080 --bind 127.0.0.1 --directory "$work/http" >"$out/http.log" 2>&1 &
http_pid=$!
ros '/tool/fetch url=http://10.0.2.2:18080/preflight.tar.gz dst-path=preflight.tar.gz' >"$out/chr-fetch.txt"
ros '/container/add name=preflight file=preflight.tar.gz interface=preflight-veth root-dir=preflight-root logging=yes stop-time=30s'
for _ in $(seq 1 120); do
  ros '/container/print' >"$out/chr-extract.txt"
  if grep -Eq '^[[:space:]]*[0-9]+[[:space:]]+S[[:space:]]+preflight([[:space:]]|$)' "$out/chr-extract.txt"; then break; fi
  if grep -Eq '^[[:space:]]*[0-9]+[[:space:]]+F[[:space:]]+preflight([[:space:]]|$)' "$out/chr-extract.txt"; then exit 2; fi
  sleep 2
done
grep -Eq '^[[:space:]]*[0-9]+[[:space:]]+S[[:space:]]+preflight([[:space:]]|$)' "$out/chr-extract.txt"
ros '/container/start [find where name=preflight]'
for _ in $(seq 1 90); do
  ros '/log/print where topics~"container"' >"$out/chr-container-log.txt"
  if grep -q ROS_PREFLIGHT_IDLE "$out/chr-container-log.txt"; then break; fi
  if grep -q 'exited with status' "$out/chr-container-log.txt"; then break; fi
  sleep 2
done
cat "$out/chr-container-log.txt"
grep -q ROS_PREFLIGHT_HELP_PASS "$out/chr-container-log.txt"
grep -q ROS_PREFLIGHT_CONFIG_PASS "$out/chr-container-log.txt"
grep -q ROS_PREFLIGHT_IDLE "$out/chr-container-log.txt"
ros '/container/stop [find where name=preflight]'
for _ in $(seq 1 40); do
  ros '/container/print' >"$out/chr-stop-state.txt"
  if grep -Eq '^[[:space:]]*[0-9]+[[:space:]]+S[[:space:]]+preflight([[:space:]]|$)' "$out/chr-stop-state.txt"; then break; fi
  sleep 1
done
grep -Eq '^[[:space:]]*[0-9]+[[:space:]]+S[[:space:]]+preflight([[:space:]]|$)' "$out/chr-stop-state.txt"
echo ROS_CHR_CONTAINER_CONFIG_AND_STOP_PASS
