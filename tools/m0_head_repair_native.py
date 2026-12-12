"""Apply only the tested inner head-repair diff over the exact frozen Linux B diagnostic."""
import hashlib,json,os,pathlib,subprocess
P=pathlib.Path
def git(*a,data=None):
    return subprocess.run(["git",*a],input=data,check=True,stdout=subprocess.PIPE).stdout
def rev(a):
    return git("rev-parse",a).decode().strip()
core="crates/wbd-engine/src/v4_rust_tcp/"
conn=core+"pktkit/vtcp/conn.rs"
tests=core+"pktkit/vtcp/conn_seeded_controls.rs"
flow=core+"flow.rs"
src="94a3e4dd3fc34f501044be81837f8e3003cc6b5f"
tested="9ff652d6e8844093a63b127c94d4073a853c37a4"
assert rev("HEAD")=="ce78b8894c0f7bc931c28f9b7230406ade497687"
assert rev(src+"^")=="f1db0ee7dc85a9227530abe0558de97877df9af8"
assert rev(tested+"^")==src
assert not git("diff",src,tested,"--",conn,flow)
raw=git("diff","--no-ext-diff","--no-color","--unified=2",src+"^",src,"--",conn,flow)
digest=hashlib.sha256(raw).hexdigest()
patch=raw.decode("utf-8")
def one(text,old,new):
    assert text.count(old)==1,(old,text.count(old))
    return text.replace(old,new)
# B's frozen observer adds a non-RTO flag to regular retry and a
# closure around RACK decisions. Keep both diagnostic sites identical.
patch=one(patch,"\n             self.resend(seq, len, fin);\n","\n             self.resend(seq, len, fin, false);\n")
for side,target in (("-","_"),("+","marked")):
    old=f"        let ({target}, wait) = self.score.detect_loss(self.now, reo);"
    observed=["        #[cfg(target_os=\"linux\")]",
              f"        let ({target}, wait) = crate::v4_rust_tcp::route4::origin::rack_scope(self.origin_diag_flow,||self.score.detect_loss(self.now,reo));",
              "        #[cfg(not(target_os=\"linux\"))]",old]
    patch=one(patch,"\n"+side+old+"\n","\n"+"".join(side+x+"\n" for x in observed))
git("apply","--recount","-C1","--index","-",data=patch.encode())
# Run the same deterministic gate against the actual measured source.
a=P(conn).read_text()
a=one(a,"mod tests {\n    use super::*;\n    use crate::v4_rust_tcp::pktkit::vtcp::bbr;",
      'mod tests {\n    mod seeded_controls { include!("conn_seeded_controls.rs"); }\n    use super::*;\n    use crate::v4_rust_tcp::pktkit::vtcp::bbr;')
P(conn).write_text(a)
P(tests).write_bytes(git("show",tested+":"+tests))
git("add",conn,tests)
assert set(git("diff","--cached","--name-only").decode().splitlines())=={flow,conn,tests}
git("diff","--cached","--check")
tree=git("write-tree").decode().strip()
stamp={k+n:v for k in ("GIT_AUTHOR_","GIT_COMMITTER_") for n,v in (
    ("NAME","M0 CI"),("EMAIL","m0-ci@example.invalid"),("DATE","1735689600 +0000"))}
new=subprocess.check_output(["git","commit-tree",tree,"-p",rev("HEAD"),"-m","M0 one supported First head repair opt-in"],env={**os.environ,**stamp}).decode().strip()
git("checkout","--detach",new)
f=P(os.environ["RUNNER_TEMP"])/"down-ack-source.json"
d=json.loads(f.read_text())
d.update(source_sha=new,tree_sha=tree,head_repair=src,head_repair_sha256=digest,head_repair_tests=tested,baseline_source=rev("HEAD^"))
f.write_text(json.dumps(d)+"\n")
with open(os.environ["GITHUB_ENV"],"a") as out:print("WBD_DOWN_ACK_SOURCE="+new,file=out)
print("M0_HEAD_REPAIR_NATIVE",json.dumps(d))
