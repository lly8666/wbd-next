"""Replay the exact signed H3120 APK's export with its prior native witness."""
import json
import os
from pathlib import Path
import tempfile

import m0_android_h3117_stock_tether_dns as observed
import m0_android_h3096_tether_data as t
import m0_android_root_fixture as f


def replay():
    assert os.environ.get("GITHUB_ACTIONS") == "true"
    assert os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted"
    assert os.environ["GITHUB_REF"] == "refs/heads/experiment/m0-win-android-integration-h3085"
    assert os.environ["GITHUB_SHA"] == f.run("git", "rev-parse", "HEAD").strip()
    with tempfile.TemporaryDirectory(prefix="wbd-owned-h3120-export-") as scratch:
        work = Path(scratch)
        observed.setup_candidate(work)
        witness = json.loads(Path("native-witness/h3117-device.json").read_text())
        assert witness["product"] == observed.SOURCE and witness["android_api"] == 36
        assert witness["stage"] == "LIVE_RELEASE_AND_STOP"
        sample = witness["cold6_on_avd"]
        assert sample["result"] == "established" and sample["tap"] == "ready"
        assert all(int(sample[k]) > 0 for k in ("accepted", "dev_tx", "dev_rx", "synack"))
        fields = " ".join(f"{k}={v}" for k, v in sample.items())
        with f.wire("wifi"), f.emulator(work, "wifi", True, api=36):
            f.build_identity(api=36)
            assert "Success" in f.adb("install", "-r", observed.APK, timeout=65)
            f.guest("wm", "dismiss-keyguard")
            # Reuse the original run's native witness, only in this clean
            # test app's private receipt. Actual export runs under app UID.
            with t.using_fixture_adbd() as enforce:
                assert enforce == "Enforcing"
                app = "/data/user/0/" + observed.PACKAGE
                uid = f.guest("stat", "-c", "%u", app)
                assert uid.isdecimal() and int(uid) >= 10000
                files = app + "/files"
                f.guest("mkdir", "-p", files)
                f.guest("chown", uid + ":" + uid, files)
                f.guest("restorecon", "-F", files)
                result = observed.export_cold6_from_actual_ui(work, files, uid, fields)
            print("H3120_EXPORT_REPLAY", observed.SOURCE, result, flush=True)


if __name__ == "__main__":
    replay()
