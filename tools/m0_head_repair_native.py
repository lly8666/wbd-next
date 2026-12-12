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
src="54ee67f2a5237ea3a6ad1508b7f42dc8ab2ab84b"
tested=src
assert rev("HEAD")=="ce78b8894c0f7bc931c28f9b7230406ade497687"
assert rev(src+"^")=="29621154ca0c94e8b036d2f882e4384787ac14e5"
base="f1db0ee7dc85a9227530abe0558de97877df9af8"
raw=git("diff","--no-ext-diff","--no-color","--unified=2",base,src,"--",conn,flow)
digest=hashlib.sha256(raw).hexdigest()
patch=raw.decode("utf-8")
def one(text,old,new):
    assert text.count(old)==1,(old,text.count(old))
    return text.replace(old,new)
# B's frozen observer adds a non-RTO flag to regular retry and a
# closure around RACK decisions. Keep both diagnostic sites identical.
patch=one(patch,"\n             self.resend(seq, len, fin);\n","\n             self.resend(seq, len, fin, false);\n")
patch=one(patch,"+        self.resend(p.seq, p.len, false);","+        self.resend(p.seq, p.len, false, false);")
# The pinned tree records true RTO versus non-RTO on resend's last argument.
# Preserve its exact call at the timeout site bordering the new arming logic.
before=P(conn).read_text().split("fn on_rto_timeout(&mut self) {",1)[1]
actual=before.split("if let Some((seq, len, fin)) = self.score.head(room) {",1)[1].splitlines()[1]
assert actual.replace(" ","")=="self.resend(seq,len,fin,true);",actual
patch=one(patch,"\n                     self.resend(seq, len, fin);\n","\n "+actual+"\n")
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
new=subprocess.check_output(["git","commit-tree",tree,"-p",rev("HEAD"),"-m","M0 one selective Recovery timeout opt-in"],env={**os.environ,**stamp}).decode().strip()
git("checkout","--detach",new)
f=P(os.environ["RUNNER_TEMP"])/"down-ack-source.json"
d=json.loads(f.read_text())
d.update(source_sha=new,tree_sha=tree,head_repair=src,head_repair_sha256=digest,head_repair_tests=tested,baseline_source=rev("HEAD^"))
f.write_text(json.dumps(d)+"\n")
with open(os.environ["GITHUB_ENV"],"a") as out:print("WBD_DOWN_ACK_SOURCE="+new,file=out)
print("M0_HEAD_REPAIR_NATIVE",json.dumps(d))
