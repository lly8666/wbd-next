#!/usr/bin/env bash
# Dedicated namespace pressure only on a disposable CI host.
set -euo pipefail
test "$GITHUB_ACTIONS" = true && test "$RUNNER_ENVIRONMENT" = github-hosted
sudo systemd-run --quiet --wait --collect --unit=wbd-next-journal-fill --property=LogNamespace=wbd-next --property=StandardOutput=journal --property=StandardError=journal --property=LogRateLimitIntervalSec=0 /usr/bin/python3 -u -c 'import os,base64
for i in range(22000):
 print("H3416-FILL-%05d:"%i+base64.b64encode(os.urandom(2800)).decode())
print("H3416_JOURNAL_BURST_END")'
sudo journalctl --namespace=wbd-next --sync
sudo systemd-run --quiet --wait --collect --unit=wbd-next-journal-tail --property=LogNamespace=wbd-next --property=StandardOutput=journal /bin/echo H3416_JOURNAL_TAIL
seen=0
for _ in $(seq 1 30);do
  sudo journalctl --namespace=wbd-next --sync
  if sudo journalctl --namespace=wbd-next --no-pager --grep='^H3416_JOURNAL_TAIL$' -n 1 -o cat | grep -Fx H3416_JOURNAL_TAIL;then seen=1;break;fi
  sleep 0.5
done
if [[ "$seen" != 1 ]];then
  sudo systemctl status systemd-journald@wbd-next.service --no-pager || true
  sudo journalctl --namespace=wbd-next --disk-usage || true
  sudo journalctl --namespace=wbd-next --no-pager -n 4 -o cat | cut -c1-110 || true
  echo 'H3416 namespace tail marker not observed';exit 1
fi
if sudo journalctl --namespace=wbd-next --no-pager --grep='^H3416-FILL-00000:' -n 1 -o cat | grep -q H3416-FILL-00000;then
  echo 'old journal message was not rotated';exit 1
fi
sudo python3 - <<'PY'
from pathlib import Path
mid=Path("/etc/machine-id").read_text().strip()
roots=[Path("/var/log/journal")/(mid+".wbd-next"),Path("/run/log/journal")/(mid+".wbd-next")]
paths=[f for root in roots if root.exists() for f in root.glob("*.journal*") if f.is_file()]
allocated=sum(f.stat().st_blocks*512 for f in paths)
print("H3416_JOURNAL_ROTATION_PASS allocated_bytes=%d files=%d"%(allocated,len(paths)))
assert paths and allocated<=48*1024*1024,(allocated,paths)
PY
