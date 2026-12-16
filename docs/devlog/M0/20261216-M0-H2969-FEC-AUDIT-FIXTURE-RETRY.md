# H2969 — frozen diagnostic artifact fixture retry

H2967 run49752208626 passed all three native jobs, each 48 cases and 306 recovered, plus rank-insufficient/retired-first-source test. H2968 run49752699687 both diagnostic builds PASS; eight Linux jobs fail identically before business, sixteen arms NOT_RUN. Exact first error: invalid route-key-hex-file: secret must be a regular owner-only file. The fixture forgot existing chmod 0600 convention. No evidence of a product failure; preserve original failed run.

Fix only test credential file permissions, reuse H2968 frozen diagnostic source a32303d585748bb6a1c51384906c0673c2526063, run49752699687 artifact16977321725 x86 and16976817722 ARM. Existing binary checksum and source readback preserved; new fixture source separately from binary. Eight independent mode/ISA jobs, clean then GE20 on same runner. No repeated builds, no new product changes, no outer wire changes. NOT_RUN until receipt. Windows real path still untested.
