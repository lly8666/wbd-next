"""Read existing native Stop receipts; no product selector or synthetic success."""
import pathlib
import re
import sys
mode, client, server = sys.argv[1:]
enabled = mode in ("fixed", "fec-fixed", "auto", "fec-auto", "game2-fec", "game4-fec")
game = mode.startswith("game")
for role, path in (("client", client), ("server", server)):
    log = pathlib.Path(path).read_text(errors="replace")
    if game:
        rows = re.findall(r"WBD_GAME_FEC_PIPELINE_STOP depth=(\d+) lanes=(\d+) peak_flights=(\d+) source_offered=(\d+) repair_copied=(\d+)", log)
        assert (bool(rows) == enabled), (role, mode, rows)
        if enabled:
            assert all(r[0] == "2" for r in rows), (role, mode, rows)
            assert any(int(r[3]) > 0 and int(r[4]) > 0 for r in rows), (role, mode, rows)
    else:
        rows = re.findall(r"WBD_FEC_MAX_PIPELINE_STOP depth=(\d+) source_copied=(\d+) repair_copied=(\d+) mixed_turns=(\d+) kind_switches=(\d+)", log)
        assert (bool(rows) == enabled), (role, mode, rows)
        if enabled:
            assert all(r[0] == "2" for r in rows), (role, mode, rows)
            assert any(int(r[1]) > 0 and int(r[2]) > 0 for r in rows), (role, mode, rows)
    xsk = re.findall(r"WBD_M0_ARCH_L4 active=1 tx_only=1 actual_zerocopy=([01]) .*routed=1", log)
    if role == "server" or xsk:
        assert xsk, (role, "missing actual XDP_OPTIONS receipt")
    print("H2963_REAL_DEFAULT", role, mode, "pipeline", rows, "zerocopy", xsk, flush=True)
