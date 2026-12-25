# H3189 actual H3186 settlement and H3187 bounded child-M4

4/4 Actions, 32/32 actual qualified legs, 256 exact TCP hash/EOF, UDP generator and zero receiver socket drops; exact source f5eb3012f2a90418dd63ad32b84b04e62fa4bf29 build 51753085710. Artifacts SHA256/CRC verified. All 32 shared queue peak1016.

H3186 actual 679657 batches, 499326 ordered index groups, 13347653 real PN entries. Unrestricted median TCP +1.84% with per-run +3.78,+4.05,-0.10,-1.93%, CPU/GiB -0.31%, UDP loss -0.034pp. At cap160 median +0.59%, but EPYC7763 reference missed target, so exclude this resource-limited comparison: remaining3 throughput median -0.78%, UDP -0.31pp, CPU/GiB -0.98%, p99 +4.68ms. No claim of stable gain/default.

H3187 strict local part of pipeline real child work verified, but cannot qualify steady hot workload: of 72176 eligibility checks, 161 launched; true actual driver window overlap only 6 (in two capped hosts). Uncapped child launched 0/1/9/0, driver overlap 0. Gate dominant child's existing pending DATA; not a test of persistent asynchronous actor capacity. On uncapped child vs same build synchronous token control median TCP -0.98%, UDP +1.94pp, CPU/GiB +2.59%; no promotion. A per-flow fence avoiding global child blockage is the next bounded stage. H3186/H3187 flags remain off.

H3185 independent exact ChaCha header protection release microbench from build51752664971: four paired rounds, identical mask witness, ~15.1% time lower x86, ~9.2% ARM within isolated HP operation; actual H3184 native log cipher=1 (ChaCha), but no current WBD throughput attributable solely to HP. No default.
