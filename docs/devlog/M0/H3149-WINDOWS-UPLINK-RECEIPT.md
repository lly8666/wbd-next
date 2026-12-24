# H3149 — Windows uplink helper receipt handling

Reported: when a configured virtual switch is removed or reconfigured, the chooser reports "没有拿到完成回执" with an index-out-of-range exception (parameter index).

The common host reads `PowerShell.HadErrors` and then assumes `Streams.Error[0]` exists. Routine silent/caught lookup errors may leave the flag set without an available error-stream element. The backend catches operation failures and reports final `Ok`, `State`, `Message`, and deletion identity in its JSON receipt. Losing this receipt can misrepresent completed cleanup and prevent the parent chooser from invalidating a removed adapter selection.

Change only the C# PowerShell bridge: use available error records when no unique receipt exists. Return the backend's unique typed success/failure receipt intact. An absent/multiple/malformed receipt is still an error. Switch creation/deletion, registry journal, physical recovery, WBD GUI/engine, drivers, and network policies are unchanged.

Qualification uses the original host and a new host compiled with the same Windows PowerShell 5.1 assembly, controlled ordinary handled-error fixtures, the unchanged backend test suite and the actual new helper's read-only self-test. The portable package reuses every original H3147 binary except the helper and records its independent source and hash. No physical switch, network adapter, user's computer, or deployed server is manipulated.

## Qualification and delivery

[First run 51534071971](https://github.com/lly8666/wbd-next/actions/runs/51534071971) stopped at a fixture C# compiler option order error, before runtime. Corrected only CI command ordering.

[Final Windows run 51534332046](https://github.com/lly8666/wbd-next/actions/runs/51534332046) PASSED. Source `2b2f72a81f9a59b0380c361d2532c835d3dddc95`:
- Historical embedded host reproduced the exact `ArgumentOutOfRangeException` with parameter `index` for both Apply and Undo on real Windows PowerShell 5.1.
- Patched host passed 7/7 cases including successful Apply/Undo with handled errors, returned removal GUID, correct actual backend rejection, and absent/multiple/malformed receipt handling.
- Unmodified backend tests 20/20 passed, including scoped repair and cleanup/repeated undo. Actual compiled helper read-only self-test found its six UI controls, adapter inventory and HCN classifier; PASS, no configuration changed.
- Original source `62dc741bd9e62e7205d374c563356237a35f1011` native GUI, engine, probe and driver bytes were preserved. Independent archive and all 19 manifest file hash checks, x64 PE check, and official driver signature checks passed. Helper remains unsigned as before.
- [Full Windows package and replacement helper](https://github.com/lly8666/wbd-next/actions/runs/51534332046/artifacts/17747121574):
  - WBD-Windows-x64-H3149.zip: 13,531,545 bytes, SHA256 `14d904bf1262e09d55b691c1c8aa59d729b0ddd9a72ac9706c5284ed7e6c6407`.
  - WBD-Uplink-Setup.exe: 117,760 bytes, SHA256 `41e6eee327f018e5fd97277e2301785a4cc433dd68492fe509635f98d507b472`.
- With a matching H3147 directory, close the helper and replace only its executable; retain settings, probe, config and registry transactions. Other versions should use the full package. Original real physical AX200 deletion/reconfiguration is still not field-verified; this revision does not change the mutating PowerShell backend.
