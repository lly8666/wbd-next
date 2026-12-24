# H3149 — Windows uplink helper receipt handling

Reported: when a configured virtual switch is removed or reconfigured, the chooser reports "没有拿到完成回执" with an index-out-of-range exception (parameter index).

The common host reads `PowerShell.HadErrors` and then assumes `Streams.Error[0]` exists. Routine silent/caught lookup errors may leave the flag set without an available error-stream element. The backend catches operation failures and reports final `Ok`, `State`, `Message`, and deletion identity in its JSON receipt. Losing this receipt can misrepresent completed cleanup and prevent the parent chooser from invalidating a removed adapter selection.

Change only the C# PowerShell bridge: use available error records when no unique receipt exists. Return the backend's unique typed success/failure receipt intact. An absent/multiple/malformed receipt is still an error. Switch creation/deletion, registry journal, physical recovery, WBD GUI/engine, drivers, and network policies are unchanged.

Qualification uses the original host and a new host compiled with the same Windows PowerShell 5.1 assembly, controlled ordinary handled-error fixtures, the unchanged backend test suite and the actual new helper's read-only self-test. The portable package reuses every original H3147 binary except the helper and records its independent source and hash. No physical switch, network adapter, user's computer, or deployed server is manipulated.
