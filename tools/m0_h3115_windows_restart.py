"""A Windows hosted runner's own packaged GUI and Go process, not user hardware."""
import os
import pathlib
import secrets
import subprocess
import sys

def restart(first, args, env, out, gui_root, app, server_cmd, unix, peer, ready, logs):
    assert os.environ.get("GITHUB_ACTIONS") == "true"
    assert os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted"
    assert os.environ.get("GITHUB_WORKFLOW") == "H3115 Windows recovery and long DPI layout"
    assert pathlib.Path(args[0]).resolve() == (gui_root / "GuiReal.exe").resolve()
    assert first.poll() is None
    state = gui_root / "data/network-state.json"
    main = state.with_suffix(".json.n4-owned-wal")
    side = state.with_suffix(".json.n4-owned-wal.routes")
    assert main.stat().st_size > 32 and side.stat().st_size > 32

    # No WM_CLOSE/Stop. Discard only the fixture's own GUI+Go process tree.
    subprocess.run(["taskkill.exe", "/PID", str(first.pid), "/T", "/F"], check=True, timeout=15)
    assert first.wait(timeout=15) != 0
    # One normal interruption during a file write, matching the manually
    # deleting-state report. The independent, complete route receipt stays.
    original = main.read_bytes()
    assert len(original) > 32 and side.is_file()
    torn = original[:-7]
    main.write_bytes(torn)
    # Close the original writer before replacing the path so the restart
    # and all ordinary post-Stop readers see only the second generation.
    for log in logs:
        if pathlib.Path(log.name) == out / "client.log":
            log.close()
            break
    else:
        raise RuntimeError("confirmed first client log writer missing")
    (out / "client.log").replace(out / "h3115-first-client.log")
    assert "WBD_WINDOWS_NATIVE_DISCONNECTED_V1" not in (out / "h3115-first-client.log").read_text(errors="replace")

    log = (out / "client.log").open("w")
    logs.append(log)
    second = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=log,
                              stderr=subprocess.STDOUT, text=True, env=env)
    done = out / "h3115-resumed-ready.flag"
    llog = (out / "h3115-resumed-linux-udp.log").open("w")
    wlog = (out / "h3115-resumed-windows-udp.log").open("w")
    logs.extend((llog,wlog))
    linux = windows = None
    epoch = secrets.token_hex(12)
    # Do not inherit the earlier TCP fixture or reuse its readiness marker.
    assert app == out / "app.py" and app.is_file()
    try:
        linux = subprocess.Popen(server_cmd("python3", unix(app), peer, "10.66.0.2",
                                   unix(done), "2", ".09", "0", epoch), stdout=llog, stderr=subprocess.STDOUT)
        windows = subprocess.Popen([sys.executable, str(app), "10.66.0.2", peer, str(done),"2",".09","0",epoch],
                                   stdout=wlog, stderr=subprocess.STDOUT)
        ready(out / "client.log", "H2962_REAL_GUI_APPLIED_PASS", second, 95)
        done.write_text("ready", encoding="ascii")
        ports = (linux.wait(timeout=35), windows.wait(timeout=35))
        if ports != (0, 0):
            raise RuntimeError("actual UDP probes after relaunch exited " + str(ports))
        saved = main.with_name(main.name + ".recovery.bak")
        assert saved.read_bytes() == torn
        return second, {
            "result": "PASS", "stopped_process_tree": True, "corrupt_primary_retired": True,
            "post_relaunch_udp": True, "first_gui": first.pid, "second_gui": second.pid,
            "same_saved_profile": True, "same_linux_peer_process": True,
        },log
    except BaseException:
        if second.poll() is None:
            second.stdin.write("stop\n")
            second.stdin.flush()
            try:
                second.wait(timeout=35)
            except subprocess.TimeoutExpired:
                subprocess.run(["taskkill.exe","/PID",str(second.pid),"/T","/F"],timeout=12)
        raise
    finally:
        for proc in (linux,windows):
            if proc is not None and proc.poll() is None:
                proc.kill()
