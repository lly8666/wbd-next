#!/usr/bin/env bash
# Same WSL host and product hashes; change ONLY fixture storage or add a separate trace.
set -euo pipefail
arm="$1"
case "$arm" in mounted|native|trace) ;; *) exit 2;; esac
root="$PWD"
dest="$root/delivery-out/$arm"
mkdir -p "$dest"
if [[ "$arm" == mounted ]]; then
    exec env WBD_W1_TRACE=0 WBD_W1_EDT=default WBD_W1_PATH_DIAG=1 DUAL_TCP_OUT="$dest" python3 -u tools/m0_w1_frozen_linux_trace.py
fi
tmp=$(mktemp -d /tmp/wbd-delivery.XXXXXX)
trap 'cp -a "$tmp/out/." "$dest/"; rm -rf "$tmp"' EXIT
mkdir "$tmp/out"
cp -a linux-dual-tcp-bundle "$tmp/bundle"
(cd "$tmp/bundle" && sha256sum -c SHA256SUMS)
trace=0
if [[ "$arm" == trace ]]; then trace=1; fi
env WBD_W1_TRACE="$trace" WBD_W1_CAPTURE="$trace" WBD_W1_EDT=default WBD_W1_PATH_DIAG=1 WBD_W1_BUNDLE="$tmp/bundle" DUAL_TCP_OUT="$tmp/out" python3 -u tools/m0_w1_frozen_linux_trace.py
