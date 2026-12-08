"""One-shot build identity and receipt for the frozen 5402 stall diagnostic."""
import hashlib
import json
import os
import pathlib
import subprocess
import sys
import tarfile

BASE = "dbac3587406dab85eb9d555ed943fcdc9203998a"
TREE = "e11dda63eed1a4fde82dd0b4dee0439b0d24e897"
SOURCE = "e49fbbedcf511766d815292c919bb310a6f94950"
PATCH_SHA = "4d9806a4a4f72cd0cb7de59ed4127ee7ec82ef3b8a8ff203518faf1c5ea8a170"
PATCH = "tools/m0_inner_stall_trace.patch"
CLIENT = ("10.66.0.2", 54393)
ORIGIN = ("192.0.2.2", 5402)
RUST_FILES = {
    "crates/wbd-engine/src/v4_rust_tcp/mod.rs",
    "crates/wbd-engine/src/v4_rust_tcp/flow.rs",
    "crates/wbd-engine/src/v4_rust_tcp/pktkit/vtcp/conn.rs",
    "crates/wbd-engine/src/v4_rust_tcp/monitor.rs",
    "crates/wbd-engine/src/v4_rust_tcp/pktkit/mod.rs",
    "crates/wbd-engine/src/v4_windows_rust_tcp.rs",
    "crates/wbd-engine/src/v4_embedded_go.rs",
    "crates/wbd-engine/src/v4_rust_tcp/stall_trace.rs",
}


def identity(fixture):
    return dict(base_sha=BASE, tree_sha=TREE, source_sha=SOURCE,
                patch_sha256=PATCH_SHA, fixture_sha=fixture)


def require_receipts(linux, windows, fixture):
    expected = identity(fixture)
    assert linux == windows == expected, (linux, windows, expected)
    return expected


def export_env(values):
    with open(os.environ["GITHUB_ENV"], "a", encoding="utf-8", newline="\n") as f:
        for k, v in values.items():
            f.write(f"{k}={v}\n")


def git(*args, data=None, env=None):
    return subprocess.run(["git", "-c", "core.autocrlf=false", *args], check=True,
                          input=data, env=env, stdout=subprocess.PIPE).stdout


def prepare():
    fixture = os.environ["GITHUB_SHA"]
    assert os.environ["GITHUB_ACTIONS"] == "true"
    assert git("rev-parse", "HEAD").decode().strip() == fixture
    patch = git("show", f"{fixture}:{PATCH}")
    assert hashlib.sha256(patch).hexdigest() == PATCH_SHA
    git("checkout", "--detach", BASE)
    git("apply", "--check", "--index", "-", data=patch)
    git("apply", "--index", "-", data=patch)
    assert set(git("diff", "--cached", "--name-only").decode().splitlines()) == RUST_FILES
    assert git("write-tree").decode().strip() == TREE
    env = os.environ.copy()
    for kind in ("AUTHOR", "COMMITTER"):
        env.update({f"GIT_{kind}_NAME": "M0 CI", f"GIT_{kind}_EMAIL": "m0-ci@example.invalid",
                    f"GIT_{kind}_DATE": "1735689600 +0000"})
    actual = git("-c", "commit.gpgSign=false", "commit-tree", TREE, "-p", BASE, "-F", "-",
                 data=b"lab: inner TCP stall metadata\n", env=env).decode().strip()
    assert actual == SOURCE, actual
    git("checkout", "--detach", actual)
    assert git("rev-parse", "HEAD").decode().strip() == SOURCE
    receipt = identity(fixture)
    (pathlib.Path(os.environ["RUNNER_TEMP"]) / "inner-stall-source.json").write_text(
        json.dumps(receipt) + "\n", encoding="utf-8")
    export_env({"WBD_INNER_STALL_SOURCE": SOURCE})
    print("WBD_INNER_STALL_BUILD " + json.dumps(receipt))


def verify():
    fixture = os.environ["GITHUB_SHA"]
    with tarfile.open("linux-quality-candidate/bundle.tar", "r:") as archive:
        members = [m for m in archive.getmembers()
                   if m.name in ("inner-stall-source.json", "./inner-stall-source.json")]
        assert len(members) == 1 and members[0].isfile(), members
        linux = json.load(archive.extractfile(members[0]))
    windows = json.loads(pathlib.Path("current-ab/inner-stall-source.json").read_text(encoding="utf-8"))
    observed = require_receipts(linux, windows, fixture)
    pathlib.Path("h2442-out/inner-stall-build-identity.json").write_text(
        json.dumps(observed) + "\n", encoding="utf-8")
    export_env({"EXPECTED_LINUX_SHA": SOURCE, "EXPECTED_PRODUCT_SHA": SOURCE,
                "FROZEN_WIN_RUN": os.environ["GITHUB_RUN_ID"]})


if __name__ == "__main__":
    {"prepare": prepare, "verify": verify}[sys.argv[1]]()
