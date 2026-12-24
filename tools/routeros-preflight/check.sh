#!/bin/sh
# Read-only container ABI/configuration preflight. Never starts the server
# or creates an interface, forwarding rule, raw socket or network service.
set -eu
cd /opt/preflight
printf 'ROS_PREFLIGHT_ARCH='; uname -m
printf 'ROS_PREFLIGHT_KERNEL='; uname -r
printf 'ROS_PREFLIGHT_LIBC='; getconf GNU_LIBC_VERSION
printf 'ROS_PREFLIGHT_BUNDLE '
sha256sum wbd-v4-server libwbd_engine.so
# These are observations, not permission/feature qualification.
if [ -r /proc/sys/net/ipv4/ip_forward ]; then
  printf 'ROS_PREFLIGHT_IP_FORWARD='; cat /proc/sys/net/ipv4/ip_forward
else
  echo ROS_PREFLIGHT_IP_FORWARD=UNREADABLE
fi
if [ -c /dev/net/tun ]; then
  echo ROS_PREFLIGHT_TUN_NODE=PRESENT
else
  echo ROS_PREFLIGHT_TUN_NODE=ABSENT
fi
if [ -r /proc/sys/net/ipv4/tcp_available_congestion_control ]; then
  printf 'ROS_PREFLIGHT_CC='; cat /proc/sys/net/ipv4/tcp_available_congestion_control
else
  echo ROS_PREFLIGHT_CC=UNREADABLE
fi
./wbd-v4-server --manage help > /tmp/ros-help.txt
grep -q 'serve --config' /tmp/ros-help.txt
echo ROS_PREFLIGHT_HELP_PASS
tmp=$(mktemp -d)
cleanup(){ rm -rf "$tmp"; }
trap cleanup EXIT
umask 077
openssl rand -hex 32 >"$tmp/route-key.hex"
openssl req -x509 -newkey rsa:2048 -nodes -days 1 \
  -subj /CN=local-preflight.example.test \
  -addext subjectAltName=DNS:local-preflight.example.test \
  -keyout "$tmp/server.key" -out "$tmp/server.crt" >/dev/null 2>&1
# Configuration-only: lo is looked up but no socket or interface is opened.
cat >"$tmp/server.json" <<JSON
{"server-name":"local-preflight.example.test","raw-interface":"lo","route-key-hex-file":"$tmp/route-key.hex","tls-cert":"$tmp/server.crt","tls-key":"$tmp/server.key","users":[{"username":"local-fixture","password":"temporary-preflight-only"}],"full-cone":false}
JSON
./wbd-v4-server --manage config check --config "$tmp/server.json"
echo ROS_PREFLIGHT_CONFIG_PASS
cleanup
trap - EXIT
if [ "${PREFLIGHT_HOLD:-0}" = 1 ]; then
  # Test only normal container process lifetime/stop, not a listening service.
  trap 'echo ROS_PREFLIGHT_TERM; exit 0' TERM INT
  echo ROS_PREFLIGHT_IDLE
  while :; do sleep 1; done
fi
