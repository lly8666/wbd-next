#!/usr/bin/env bash
# This runs only in the isolated ephemeral GitHub WSL guest.
set -euo pipefail
test "$EUID" = 0
test -d /mnt
source_pin=742fb8a25c8740a1b93251ed33da08a60b8353aa
test ! -e /tmp/wbd-h3069-seeded-tc
work=$(mktemp -d /tmp/wbd-h3069-seed.XXXXXX)
namespace="wbd-h3069-seed-$$"
ip netns add "$namespace"
cleanup() {
  ip netns del "$namespace"
  test "${work%/*}" = /tmp
  rm -rf -- "$work"
}
trap cleanup EXIT
probe() {
  local tool="$1"
  ip netns exec "$namespace" "$tool" qdisc replace dev lo root netem delay 200ms loss gemodel 7.107143% 25% 90% 0.1% seed 613802 || return
  ip netns exec "$namespace" "$tool" -j qdisc show dev lo | python3 -c 'import json,sys
q=[q for q in json.load(sys.stdin) if q["kind"]=="netem"]
assert len(q)==1 and int(str(q[0]["options"].get("seed",0)),0)==613802'
}
if probe "$(command -v tc)"; then
  cp -- "$(command -v tc)" /tmp/wbd-h3069-seeded-tc
else
  apt-get update -qq
  DEBIAN_FRONTEND=noninteractive apt-get install -y -qq build-essential git pkg-config libmnl-dev
  git -C "$work" init -q
  git -C "$work" -c credential.helper= fetch --depth 1 https://github.com/iproute2/iproute2.git "$source_pin"
  git -C "$work" checkout --detach FETCH_HEAD
  test "$(git -C "$work" rev-parse HEAD)" = "$source_pin"
  (
    cd "$work"
    ./configure >/dev/null
    make -j2 -C lib
    make -j2 -C tc
  ) >"$work/compile.log" 2>&1 || { tail -80 "$work/compile.log"; exit 1; }
  cp -- "$work/tc/tc" /tmp/wbd-h3069-seeded-tc
fi
probe /tmp/wbd-h3069-seeded-tc
echo "WBD_H3069_NETEM_SEED_READBACK=613802 kernel=$(uname -r)"
