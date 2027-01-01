#!/usr/bin/env bash
# Isolated disposable capability check. No production endpoint or network rules.
set -euo pipefail
name=ros-socket-check
out="$PWD/evidence"
mkdir -p "$out"
started=0
http_pid=
ros(){ quickchr exec "$name" -- "$1"; }
cleanup(){
  rc=$?
  trap - EXIT
  if [ "$started" -eq 1 ]; then
    ros '/container/print detail where name=ros-socket-check' >"$out/container-final.txt" 2>&1 || :
    ros '/log/print where topics~"container"' >"$out/container-log.txt" 2>&1 || :
    quickchr stop "$name" >"$out/chr-stop.txt" 2>&1 || :
  fi
  if [ -n "$http_pid" ]; then kill "$http_pid" 2>/dev/null || :; fi
  printf 'exit=%s\n' "$rc" >"$out/result.txt"
  exit "$rc"
}
trap cleanup EXIT
quickchr start --name "$name" --version 7.21.5 --arch x86 --cpu 2 --mem 2048 --boot-size 4G --add-network user --add-package container --device-mode-enable container --secure-login --timeout-extra 120
started=1
ros '/system/resource/print' >"$out/resource.txt"
ros '/system/package/print' >"$out/packages.txt"
ros '/system/device-mode/print' >"$out/device-mode.txt"
ros '/system/license/print' >"$out/license.txt"
ros '/interface/veth/add name=veth-socket-check address=172.31.250.2/30'
python3 -m http.server 18080 --bind 127.0.0.1 --directory "$PWD/payload" >"$out/http.log" 2>&1 &
http_pid=$!
ros '/tool/fetch url=http://10.0.2.2:18080/ros-socket-check.tar.gz dst-path=ros-socket-check.tar.gz' >"$out/fetch.txt"
ros '/container/add name=ros-socket-check file=ros-socket-check.tar.gz interface=veth-socket-check root-dir=ros-socket-check-root logging=yes start-on-boot=no'
for i in $(seq 1 90);do
  ros '/container/print' >"$out/extract.txt"
  if grep -Eq '^[[:space:]]*[0-9]+[[:space:]]+S[[:space:]]+ros-socket-check([[:space:]]|$)' "$out/extract.txt";then break;fi
  if grep -Eq '^[[:space:]]*[0-9]+[[:space:]]+F[[:space:]]+ros-socket-check([[:space:]]|$)' "$out/extract.txt";then exit 2;fi
  sleep 2
done
grep -Eq '^[[:space:]]*[0-9]+[[:space:]]+S[[:space:]]+ros-socket-check([[:space:]]|$)' "$out/extract.txt"
ros '/container/start [find where name=ros-socket-check]'
for i in $(seq 1 45);do
  ros '/log/print where topics~"container"' >"$out/container-log.txt"
  if grep -q 'ROS_SOCKET_CHECK_DONE' "$out/container-log.txt";then break;fi
  sleep 2
done
grep 'ROS_SOCKET_CHECK' "$out/container-log.txt"
grep -F 'ROS_SOCKET_CHECK_DONE no_traffic=1 no_global_change=1 no_capability_change=1' "$out/container-log.txt"
