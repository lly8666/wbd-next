"""CI-only build of the exact original-DATA witness on the already pinned ACK diagnostic tree."""
import hashlib,json,os,pathlib,re,subprocess,sys
import m0_down_ack_native as ack
P=pathlib.Path
RUN_TEMP=P(os.environ["RUNNER_TEMP"])
ROLE=sys.argv[1]
FIXTURE=os.environ["GITHUB_SHA"]
RUST="crates/wbd-engine/src/"
CORE=RUST+"v4_rust_tcp/"
ORIGINAL="tools/m0_original_data_diag.rs"
def git(*a,data=None):
    return subprocess.run(["git","-c","core.autocrlf=false",*a],input=data,check=True,stdout=subprocess.PIPE).stdout
def read(path):return P(path).read_text(encoding="utf-8")
def write(path,value):P(path).write_bytes(value.encode("utf-8"))
def one(src,a,b):
    assert src.count(a)==1,("ORIGIN_DIAG_EXACT_ANCHOR",a[:100],src.count(a))
    return src.replace(a,b)
def get(path):return git("show",FIXTURE+":"+path)
def edit(path,pairs):
    s=read(path)
    for a,b in pairs:s=one(s,a,b)
    write(path,s)
def manifest(src,tree,old,role):
    return dict(schema="M0_ORIGINAL_DATA_V1",fixture_sha=FIXTURE,role=role,source_sha=src,
                exact_acked_tree=old,tree_sha=tree,base_sha=ack.PINS[role]["stock"])
def verify():
    assert git("rev-parse","HEAD").decode().strip()==FIXTURE
    frames={}
    def read_json(folder,n):return json.loads((folder/n).read_text(encoding="utf-8-sig"))
    def digest(p):
        with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
    for role,folder in (("windows",P("current-ab")),("linux",P("linux-dual-tcp-candidate"))):
        r=read_json(folder,"down-ack-source.json")
        exp=manifest(r["source_sha"],r["tree_sha"],ack.PINS[role]["newtree"],role)
        roll=os.environ.get("WBD_ORIGINAL_CAL_ROLLING_ARM")
        if roll in ("B","C"):
            exp["fixture_sha"]=os.environ["WBD_ORIGINAL_ROLLING_"+role.upper()+"_FIXTURE"]
            if roll=="C":exp["retx_overlay_sha256"]="3ed9c110d1180c385dd5c4756e3dbd73741b0fbe9919adc98ae25ab7ad2e3f56"
        else:
            if role=="linux":
                exp["fixture_sha"]="a6c506d9c7018c177cf4bab8569fb5d685b485e4"
                assert r["tree_sha"]=="42bf22f8cfe05e47af0431757de47e69cbc470c9"
            if role=="windows" and os.environ.get("WBD_ORIGINAL_CAL_SPARSE_WRITES")=="1":
                exp["fixture_sha"]="d7fd18b35cdfd2dd61051f03a3d338715bbe5c5d"
        assert r==exp
        assert all(re.fullmatch(r"[0-9a-f]{40}",r[k]) for k in ("tree_sha","source_sha")) and r["tree_sha"]!=r["exact_acked_tree"]
        frames[role]=r
    wp=P("current-ab");lp=P("linux-dual-tcp-candidate")
    dll=read_json(wp,"current-dll-manifest.json");go=read_json(wp,"timer-go-manifest.json");lm=read_json(lp,"manifest.json")
    assert frames["windows"]["source_sha"]==dll["source_sha"]==go["source_sha"] and dll["lab"] is False
    assert frames["linux"]["source_sha"]==lm["source_sha"] and lm["architecture"]=="x86_64"
    assert dll["dll"]==digest(wp/"wbd_engine.dll") and go["exe"]==digest(wp/"wbd-client-embedded.exe")=="c613fc0eb38a846f7f71b54d6dfb87688c4625176cdd403a4cab73d108695a0f"
    assert all(digest(lp/name)==process for name,process in lm["sha256"].items())
    write("h2442-out/inner-stall-build-identity.json",json.dumps(frames)+"\n")
    with open(os.environ["GITHUB_ENV"],"a",encoding="utf-8") as f:
        for k,v in (("EXPECTED_PRODUCT_SHA",frames["windows"]["source_sha"]),
                    ("EXPECTED_LINUX_SHA",frames["linux"]["source_sha"]),("HELD300_WIN_EXE",go["exe"]),
                    ("HELD300_WIN_DLL",dll["dll"]),("FROZEN_WIN_RUN",os.environ["GITHUB_RUN_ID"])):
            f.write(k+"="+v+"\n")
    print("WBD_M0_ORIGINAL_DATA_EXACT_PACKAGES "+json.dumps(frames))
def windows_multi_calibration(path):
    s=read(path)
    # Keep one owned ACK ticket/FIFO at a time. Only move completed witness rows
    # after the original synchronous slot settlement. The live below mode and
    # ordinary-submit compatibility path still have exactly their old behavior.
    s=one(s,"static CAL_COMPLETE:AtomicBool=AtomicBool::new(false);\n",
           "static CAL_COMPLETE:AtomicBool=AtomicBool::new(false);\n"
           "static FIRST_DATA_ROWS:Mutex<Vec<Row>>=Mutex::new(Vec::new());\n"
           "const FIRST_DATA_CAP:usize=3;\n"
           "pub(crate) fn ordinary_submit_selected()->bool{config().is_some_and(|c|c.mode==ORDINARY_SUBMIT)}\n"
           "fn first_data_multi()->bool{\n"
           "    static M:OnceLock<bool>=OnceLock::new();\n"
           "    *M.get_or_init(||config().is_some_and(|c|c.mode==ORDINARY)&&std::env::var(\"WBD_M0_ROUTE4_POST_FIRSTDATA\").as_deref()==Ok(\"1\"))\n"
           "}\n")
    s=one(s,"""                r.stage=stage;r.enter=enter;r.exit=exit;r.pn=pn;r.entry=self.entry;
""","""                r.stage=stage;r.enter=enter;r.exit=exit;r.pn=pn;r.entry=self.entry;
                if first_data_multi(){
                    if let Ok(mut saved)=FIRST_DATA_ROWS.lock(){
                        if saved.len()<FIRST_DATA_CAP{
                            if let Some(done)=row.take(){saved.push(done);}
                        }
                        if saved.len()<FIRST_DATA_CAP{ISSUED.store(false,Relaxed);}
                    }
                }
""")
    s=one(s,"""    if c.mode==ORDINARY_SUBMIT{
        if let Ok(rows)=CAL_ROWS.lock(){write_stop(c,&rows);}""","""    if first_data_multi(){
        // Stop runs after the worker is joined. Never claim a pending ACK as COPY.
        if let (Ok(mut row),Ok(mut saved))=(ROW.lock(),FIRST_DATA_ROWS.lock()){
            if saved.len()<FIRST_DATA_CAP{
                if let Some(pending)=row.take(){saved.push(pending);}
            }
            write_stop(c,&saved);
        }
    }else if c.mode==ORDINARY_SUBMIT{
        if let Ok(rows)=CAL_ROWS.lock(){write_stop(c,&rows);}""")
    write(path,s)

def rolling_windows(path):
    s=read(path)
    s=one(s,"    fn limit()->usize{if app_gap_name().is_some(){HEAD_ROWS}",
        """    fn rolling_requested()->bool{
        static MODE:OnceLock<bool>=OnceLock::new();
        multi_requested()&&*MODE.get_or_init(||std::env::var("WBD_M0_ROUTE4_POST_ROLLING").as_deref()==Ok("1"))
    }
    fn limit()->usize{if app_gap_name().is_some()&&!rolling_requested(){HEAD_ROWS}""")
    s=one(s,"""            match *self{
                Self::Waiting if pre_drive&&signaled=>{
                    let tag=candidate?;
                    let until=at.saturating_add(HEAD_US);""","""            let reusable=rolling_requested();
            let advanced=|old:HeadTag|candidate.is_some_and(|t|
                (t.0,t.1)==(old.0,old.1)&&(1..0x8000_0000).contains(&t.2.wrapping_sub(old.2)));
            if reusable{
                if let Self::Muted(old)=*self {
                    if advanced(old)||(!signaled&&pre_drive){*self=Self::Waiting;}
                }
            }
            match *self{
                Self::Waiting if pre_drive&&signaled=>{
                    let tag=candidate?;
                    // A short live pulse cannot consume the rest of the arm; a
                    // still-held head stays observable until actual recovery/STOP.
                    let hold=if reusable&&app_gap_name().is_some(){425_000_000}else{HEAD_US};
                    let until=at.saturating_add(hold);""")
    s=one(s,"""                    *self=Self::Closed;
                    Some((w.id,why))""","""                    *self=if reusable{Self::Muted(w.tag)}else{Self::Closed};
                    Some((w.id,why))""")
    s=one(s,"""|tag,start,until|slot().lock().ok()?.begin(tag,start,until,false)))
        }else{""","""|tag,start,until|slot().lock().ok()?.begin(tag,start,until,rolling_requested())))
        }else{""")
    s=one(s,"""if in_head(|h|h.close(id,multi_requested()&&app_gap_name().is_none())){""",
        """if in_head(|h|h.close(id,multi_requested()&&(app_gap_name().is_none()||rolling_requested()))){""")
    write(path,s)

def latch_windows(path):
    s=read(path)
    s=one(s,"    fn rolling_requested()->bool{",
        """    #[derive(Clone,Copy)]
    struct AppPulseLatch{spent:bool}
    impl AppPulseLatch{
        const fn new()->Self{Self{spent:false}}
        fn observe(&mut self,high:bool){if !high{self.spent=false;}}
        fn take(&mut self)->bool{if self.spent{false}else{self.spent=true;true}}
    }
    thread_local!{
        static ROLLING_APP_LATCH:std::cell::Cell<AppPulseLatch>=const{std::cell::Cell::new(AppPulseLatch::new())};
    }
    fn app_pulse_latch<R>(f:impl FnOnce(&mut AppPulseLatch)->R)->R{
        ROLLING_APP_LATCH.with(|c|{let mut l=c.get();let out=f(&mut l);c.set(l);out})
    }
    #[test]
    fn w1q_rolling_app_latch_observed_low_only(){
        let mut l=AppPulseLatch::new();
        l.observe(true);assert!(l.take());
        // Owner frontier move/short close does not consume a new application edge.
        for _ in 0..3{l.observe(true);assert!(!l.take());}
        l.observe(false);
        l.observe(true);assert!(l.take());assert!(!l.take());
    }
    fn rolling_requested()->bool{""")
    s=one(s,"""            let reusable=rolling_requested();
            let advanced=|old:HeadTag|""","""            let reusable=rolling_requested();
            let live=reusable&&app_gap_name().is_some();
            if live&&pre_drive{app_pulse_latch(|p|p.observe(signaled));}
            let advanced=|old:HeadTag|""")
    s=one(s,"""                    let tag=candidate?;
                    // A short live pulse""","""                    let tag=candidate?;
                    if live&&!app_pulse_latch(|p|p.take()){return None}
                    // A short live pulse""")
    s=one(s,"""                        Self::Held(Watch{id,tag,until,c:[None;CANDIDATES]})
                    }else{Self::Closed};
                    None
                },
                Self::Held(w)=>{
                    let same=""","""                        Self::Held(Watch{id,tag,until,c:[None;CANDIDATES]})
                    }else if live{Self::Muted(tag)}else{Self::Closed};
                    None
                },
                Self::Held(w)=>{
                    let same=""")
    s=one(s,"""            APP_EVENT.with(|s|s.set((0,0,false)));
            unsafe{CloseHandle""","""            APP_EVENT.with(|s|s.set((0,0,false)));
            ROLLING_APP_LATCH.with(|s|s.set(AppPulseLatch::new()));
            unsafe{CloseHandle""")
    write(path,s)

def cover_ack_windows(route,ack_path):
    s=read(route)
    s=one(s,"""        let first=mode==ack::ORDINARY&&first_data_requested()&&!ack::ordinary_submit_selected();""",
              """        let cover=mode==ack::COVER_SUBMIT;
        let first=mode==ack::ORDINARY&&first_data_requested()&&!ack::ordinary_submit_selected();""")
    s=one(s,"""        if (first&&s.seq!=pre)||(!first&&(app_gap_name().is_none()||gap_rank(pre,s.seq,len)!=Some(0))){return None}""",
              """        if cover{
            if !(first_data_requested()||app_gap_name().is_some())||gap_rank(pre,s.seq,len)!=Some(1){return None}
        }else if (first&&s.seq!=pre)||(!first&&(app_gap_name().is_none()||gap_rank(pre,s.seq,len)!=Some(0))){return None}""")
    s=one(s,"ticket.0!=w.id||(!first&&ticket.1!=1)||w.tag.0!=owner||w.tag.2!=pre",
              "ticket.0!=w.id||(!first&&!cover&&ticket.1!=1)||w.tag.0!=owner||w.tag.2!=pre")
    s=one(s,"ack::Scope{mode,ordinal:w.id as u64,data_pn:c.src.pn,owner,flow:w.tag.1,pre}",
             "ack::Scope{mode,ordinal:w.id as u64,data_pn:c.src.pn,owner,flow:w.tag.1,pre,end:s.seq.wrapping_add(u32::from(len))}")
    s=one(s,"ack::Scope{mode,ordinal:0,data_pn:0,owner,flow:0,pre}",
             "ack::Scope{mode,ordinal:0,data_pn:0,owner,flow:0,pre,end:pre}")
    write(route,s)
    s=read(ack_path)
    s=one(s,"const ORDINARY_SUBMIT:u8=3;\n","const ORDINARY_SUBMIT:u8=3;\npub(crate) const COVER_SUBMIT:u8=4;\n")
    s=one(s,"static CAL_COMPLETE:AtomicBool=AtomicBool::new(false);\n",
            "static CAL_COMPLETE:AtomicBool=AtomicBool::new(false);\nstatic COVER_SEED:Mutex<Option<(Scope,u32,u64)>>=Mutex::new(None);\n")
    s=one(s,'Ok("ordinary-submit")=>ORDINARY_SUBMIT,_=>return None',
            'Ok("ordinary-submit")=>ORDINARY_SUBMIT,Ok("covering-submit")=>COVER_SUBMIT,_=>return None')
    s=one(s,"        &&config().is_some_and(|c|c.mode==ORDINARY_SUBMIT)\n",
            "        &&config().is_some_and(|c|matches!(c.mode,ORDINARY_SUBMIT|COVER_SUBMIT))\n")
    s=one(s,"pub(crate) owner:u64,pub(crate) flow:u64,pub(crate) pre:u32,",
            "pub(crate) owner:u64,pub(crate) flow:u64,pub(crate) pre:u32,pub(crate) end:u32,")
    s=one(s,"mode:ORDINARY_SUBMIT,ordinal:0,data_pn:0,owner,flow:0,pre:0}",
            "mode:ORDINARY_SUBMIT,ordinal:0,data_pn:0,owner,flow:0,pre:0,end:0}")
    s=one(s,"mode:BELOW,ordinal:1,data_pn:2,owner:owner(),flow:3,pre}",
            "mode:BELOW,ordinal:1,data_pn:2,owner:owner(),flow:3,pre,end:pre}")
    s=one(s,"""    let (post,_)=after?;
    let (i,key)=one_new_ack(scope,post,frames)?;""","""    let (post,_)=after?;
    if scope.mode==COVER_SUBMIT{
        // Observe the actual owner after its real data-processing turn. No
        // ACK is created here; delayed ACKs qualify only on native submission.
        let delta=post.wrapping_sub(scope.pre);
        let end=scope.end.wrapping_sub(scope.pre);
        if scope.ordinal>0&&scope.data_pn>0&&scope.owner>0&&scope.flow>0&&
            (1..=0x7fff_ffff).contains(&delta)&&0<end&&end<=delta{
            let mut slot=COVER_SEED.lock().ok()?;
            if slot.is_none(){*slot=Some((scope,post,stamp()));ISSUED.store(true,Relaxed);}
        }
        return None
    }
    let (i,key)=one_new_ack(scope,post,frames)?;""")
    s=one(s,"""    let seed={
        let Ok(r)=ROW.lock()else{return};""","""    if config().is_some_and(|c|c.mode==COVER_SUBMIT){
        let Some((scope,post,advanced))=COVER_SEED.lock().ok().and_then(|s|*s)else{return};
        if scope.owner!=owner||advanced>enter{return}
        let Ok(mut rows)=CAL_ROWS.lock()else{return};
        for (slot,kind,pn,ip) in slots{
            if slot>=o.accepted_prefix||kind!=2||pn==0{continue}
            let Some(key)=canonical(ip)else{continue};
            if ack_num(&key).wrapping_sub(post)>0x7fff_ffff{continue}
            rows.push(Row{scope,post,key,gen_at:advanced,enter,exit,pn,entry,stage:ATTEMPT|COPY});
            CAL_COMPLETE.store(true,Relaxed);
            break
        }
        return
    }
    let seed={
        let Ok(r)=ROW.lock()else{return};""")
    s=one(s,"""    }else if c.mode==ORDINARY_SUBMIT{
        if let Ok(rows)=CAL_ROWS.lock(){write_stop(c,&rows);}""","""    }else if matches!(c.mode,ORDINARY_SUBMIT|COVER_SUBMIT){
        if let Ok(rows)=CAL_ROWS.lock(){write_stop(c,&rows);}""")
    write(ack_path,s)

def rolling_cover_windows(route,ack_path):
    # Same real owner marker and native copied-prefix path as the short control.
    # Only the diagnostic slot lifetime changes: first cover per real app pulse.
    edit(route,[("let cover=mode==ack::COVER_SUBMIT;","let cover=ack::cover_mode(mode);")])
    s=read(ack_path)
    s=one(s,"pub(crate) const COVER_SUBMIT:u8=4;\n",
            "pub(crate) const COVER_SUBMIT:u8=4;\nconst ROLLING_COVER_SUBMIT:u8=5;\n"
            "pub(crate) fn cover_mode(mode:u8)->bool{matches!(mode,COVER_SUBMIT|ROLLING_COVER_SUBMIT)}\n")
    s=one(s,"static COVER_SEED:Mutex<Option<(Scope,u32,u64)>>=Mutex::new(None);\n",
            """struct CoverSlots {last:u64,pending:Option<(Scope,u32,u64)>}
impl CoverSlots {
    const fn new()->Self{Self{last:0,pending:None}}
    fn arm(&mut self,scope:Scope,post:u32,at:u64)->bool{
        let cap=if scope.mode==ROLLING_COVER_SUBMIT {FIRST_DATA_CAP as u64}else{1};
        // Short calibration consumes only one slot, irrespective of episode ID.
        if self.last>=scope.ordinal||scope.mode==COVER_SUBMIT&&self.last!=0
            ||scope.mode==ROLLING_COVER_SUBMIT&&scope.ordinal>cap{return false}
        self.last=scope.ordinal;self.pending=Some((scope,post,at));true
    }
}
static COVER_SEED:Mutex<CoverSlots>=Mutex::new(CoverSlots::new());
#[test]
fn w1q_rolling_cover_slots_only_next_owned_pulse(){
    fn scope(i:u64)->Scope{Scope{mode:ROLLING_COVER_SUBMIT,ordinal:i,data_pn:10+i,owner:5,flow:6,pre:100,end:120}}
    let mut slots=CoverSlots::new();
    assert!(slots.arm(scope(1),120,15));
    assert!(!slots.arm(scope(1),120,16));
    assert_eq!(slots.pending.take().unwrap().0.data_pn,11);
    assert!(!slots.arm(scope(1),120,17));
    assert!(slots.arm(scope(2),120,20));
    assert!(slots.arm(scope(3),120,30));
    assert_eq!(slots.pending.take().unwrap().0.data_pn,13);
    assert!(!slots.arm(scope(4),120,40));
    let mut one=CoverSlots::new();
    assert!(one.arm(Scope{mode:COVER_SUBMIT,..scope(2)},120,20));
    assert!(!one.arm(Scope{mode:COVER_SUBMIT,..scope(3)},120,30));
}
""")
    s=one(s,'Ok("covering-submit")=>COVER_SUBMIT,_=>return None',
            'Ok("covering-submit")=>COVER_SUBMIT,Ok("rolling-cover")=>ROLLING_COVER_SUBMIT,_=>return None')
    s=one(s,"    if owner()==0||ISSUED.load(Relaxed){return None}",
            """    if owner()==0{return None}
    if config().is_some_and(|c|c.mode==ROLLING_COVER_SUBMIT){
        return (!CAL_COMPLETE.load(Relaxed)).then_some(ROLLING_COVER_SUBMIT)
    }
    if ISSUED.load(Relaxed){return None}""")
    s=one(s,"matches!(c.mode,ORDINARY_SUBMIT|COVER_SUBMIT))",
            "c.mode==ORDINARY_SUBMIT||cover_mode(c.mode))")
    s=one(s,"if scope.mode==COVER_SUBMIT{\n        // Observe","if cover_mode(scope.mode){\n        // Observe")
    s=one(s,"if slot.is_none(){*slot=Some((scope,post,stamp()));ISSUED.store(true,Relaxed);}",
            "if slot.arm(scope,post,stamp()){ISSUED.store(true,Relaxed);}")
    s=one(s,"""    if config().is_some_and(|c|c.mode==COVER_SUBMIT){
        let Some((scope,post,advanced))=COVER_SEED.lock().ok().and_then(|s|*s)else{return};""",
            """    if config().is_some_and(|c|cover_mode(c.mode)){
        let Ok(mut state)=COVER_SEED.lock()else{return};
        let Some((scope,post,advanced))=state.pending else{return};""")
    s=one(s,"""            CAL_COMPLETE.store(true,Relaxed);
            break
        }
        return
    }
    let seed={""",
            """            state.pending=None;
            if scope.mode==ROLLING_COVER_SUBMIT{ISSUED.store(false,Relaxed);}
            if scope.mode==COVER_SUBMIT||rows.len()==FIRST_DATA_CAP{CAL_COMPLETE.store(true,Relaxed);}
            break
        }
        return
    }
    let seed={""")
    s=one(s,"}else if matches!(c.mode,ORDINARY_SUBMIT|COVER_SUBMIT){",
            "}else if c.mode==ORDINARY_SUBMIT||cover_mode(c.mode){")
    write(ack_path,s)

def rolling_cover_linux(route,origin):
    # Keep the existing authenticated RX, disposition, 3 x 2 row and 2s
    # hold caps. Early ordinary RTOs cannot consume the late-copy sample budget.
    edit(route,[
        ('Ok("1")=>1,Ok("calibration")=>2,_=>0}', 'Ok("1")=>1,Ok("calibration")=>2,Ok("rolling-cover")=>3,_=>0}'),
        ("""        if mode()!=1||pn==0||span==0||span>=0x8000_0000||!bind(gen){return}
        let now=stamp();
        if now<UNTIL.load(SeqCst){return}""",
         """        let mode=mode();
        if !matches!(mode,1|3)||pn==0||span==0||span>=0x8000_0000||!bind(gen){return}
        let now=stamp();
        if (mode==3&&!origin::late_cover_retry(gen,seq,span,now))||now<UNTIL.load(SeqCst){return}"""),
        ("        match mode(){\n            1=>{", "        match mode(){\n            1|3=>{"),
    ])
    s=read(origin)
    s+= """
// Lab coverage selection only; the caller already saw a real native COPY.
const COVER_AGE_US:u64=850_000;
fn late_cover_range(head:u32,when:u64,seq:u32,span:usize,now:u64)->bool{
    now.saturating_sub(when)>=COVER_AGE_US&&(head.wrapping_sub(seq) as usize)<span
}
pub(super) fn late_cover_retry(gen:u32,seq:u32,span:usize,now:u64)->bool{
    if mode()!=2{return false}
    STATE.with(|s|{
        let s=s.borrow();
        !s.epoch&&s.gen==gen&&s.live.is_some_and(|(head,when)|late_cover_range(head,when,seq,span,now))
    })
}
#[test]
fn rolling_cover_late_copy_same_oldest_head_only(){
    let before=u32::MAX-30;
    assert!(!late_cover_range(1,10,before,64,850_009));
    assert!(late_cover_range(1,10,before,64,850_010));
    assert!(!late_cover_range(1,10,before,31,850_010));
    assert!(!late_cover_range(1,10,2,64,850_010));
}
"""
    write(origin,s)

def layer_candidate(raw):
    # The exact separately tested retx-v1 artifact is the sole recovery delta.
    # The historical diagnostic tree adds route4_rto only as an observation
    # discriminator and reads the old UNA in that branch. Keep those hooks;
    # neither fact changes retry admission or clock decisions.
    assert hashlib.sha256(raw).hexdigest()=="3ed9c110d1180c385dd5c4756e3dbd73741b0fbe9919adc98ae25ab7ad2e3f56"
    conn=read(CORE+"pktkit/vtcp/conn.rs")
    if ROLE=="windows":
        # Historical Windows witness excludes Linux's resend hook at checkout.
        assert "fn resend(&mut self, seq: u32, len: u32, fin: bool) {" in conn and "fin: bool, route4_rto:bool)" not in conn
        got={s.rsplit("\t",1)[1] for s in git("apply","--numstat","-",data=raw).decode().splitlines()}
        assert got=={CORE+"pktkit/vtcp/conn.rs",CORE+"pktkit/vtcp/scoreboard.rs"}
        git("apply","--check","--index","-",data=raw)
        git("apply","--index","-",data=raw)
        print("WBD_M0_ORIGINAL_EXACT_RETRY_V1_RAW_WINDOWS")
        return got
    assert "fin: bool, route4_rto:bool)" in conn
    adapted=[]
    changed=[0,0,0]
    h=""
    for l in raw.decode("utf-8").splitlines(keepends=True):
        if l.startswith("@@ "): h=l
        if "fn resend(&mut self, seq: u32, len: u32, fin: bool)" in l:
            l=l.replace("fin: bool)","fin: bool, route4_rto:bool)");changed[0]+=1
        if "self.resend(seq, len, fin)" in l or "self.resend(seq,len,fin)" in l:
            tag="true" if h.startswith("@@ -5658,") else "false"
            l=l.replace("self.resend(seq, len, fin)","self.resend(seq, len, fin, "+tag+")")
            l=l.replace("self.resend(seq,len,fin)","self.resend(seq,len,fin,"+tag+")")
            changed[1]+=1
        if l=="-        let una = sb.una();\n":
            l=" "+l[1:];changed[2]+=1
        adapted.append(l)
    assert changed==[2,6,1],"ORIGINAL_CANDIDATE_DIAGNOSTIC_ONLY_ADAPTATION"
    patch="".join(adapted).encode("utf-8")
    got={s.rsplit("\t",1)[1] for s in git("apply","--recount","--numstat","-",data=patch).decode().splitlines()}
    assert got=={CORE+"pktkit/vtcp/conn.rs",CORE+"pktkit/vtcp/scoreboard.rs"}
    git("apply","--recount","--check","--index","-",data=patch)
    git("apply","--recount","--index","-",data=patch)
    print("WBD_M0_ORIGINAL_EXACT_RETRY_V1_PLUS_EXISTING_DIAG")
    return got

def prepare():
    assert ROLE in {"windows","linux"} and os.environ["GITHUB_ACTIONS"]=="true"
    assert git("rev-parse","HEAD").decode().strip()==FIXTURE
    rolling=os.environ.get("WBD_M0_ORIGINAL_ROLLING_BUILD")=="1"
    rolling_cover=os.environ.get("WBD_M0_ORIGINAL_ROLLING_COVER_BUILD")=="1"
    if rolling_cover:assert rolling
    frontier=os.environ.get("WBD_M0_ORIGINAL_FRONTIER_BUILD")=="1"
    if frontier:
        assert rolling and rolling_cover
        exec(compile(get("tools/m0_frontier_probe_native.py"),"m0_frontier_probe_native.py","exec"),globals())
    raw=get("tools/m0_original_data_roll.rs" if rolling else ORIGINAL) if ROLE=="linux" else None
    candidate=os.environ.get("WBD_M0_ORIGINAL_CANDIDATE")=="1"
    retx=get("tools/m0_native_retx_v1.patch") if candidate else None
    ack.prepare(ROLE)
    parent=git("rev-parse","HEAD^{tree}").decode().strip()
    assert parent==ack.PINS[ROLE]["newtree"]
    retx_paths=layer_candidate(retx) if candidate else set()
    if ROLE=="windows":
        path=CORE+"route4.rs"
        assert git("hash-object",path).decode().strip()=="18cc25303fc3a5cbcd35f404b995d15b43ad1430"
        s=read(path)
        a="""    pub(crate) struct DownAppEvent(usize);"""
        s=one(s,a,"""    fn first_data_requested()->bool{
        static REQUEST:OnceLock<bool>=OnceLock::new();
        multi_requested()&&app_gap_name().is_none()&&*REQUEST.get_or_init(||
            std::env::var("WBD_M0_ROUTE4_POST_FIRSTDATA").as_deref()==Ok("1"))
    }
"""+a)
        s=one(s,"""        let ended=if app_gap_name().is_some(){""","""        let ended=if first_data_requested(){
            in_head(|h|h.app_sync(tag,at,allow_arm,on&&multi,
                |tag,start,until|slot().lock().ok()?.begin(tag,start,until,true)))
        }else if app_gap_name().is_some(){""")
        s=one(s,"""        if mode==ack::ORDINARY{
            // Real established data-processing turn, not SYN/control or a late duplicate.""","""        let first=mode==ack::ORDINARY&&first_data_requested();
        if mode==ack::ORDINARY&&!first{
            // Real established data-processing turn, not SYN/control or a late duplicate.""")
        s=one(s,"""        if app_gap_name().is_none()||gap_rank(pre,s.seq,len)!=Some(0){return None}""",
              """        if (first&&s.seq!=pre)||(!first&&(app_gap_name().is_none()||gap_rank(pre,s.seq,len)!=Some(0))){return None}""")
        s=one(s,"""            if ticket!=(w.id,1)||w.tag.0!=owner||w.tag.2!=pre{return None}
            let c=w.c[0].as_ref()?;""","""            if ticket.0!=w.id||(!first&&ticket.1!=1)||w.tag.0!=owner||w.tag.2!=pre{return None}
            let c=w.c.get(ticket.1.checked_sub(1)?)?.as_ref()?;""")
        write(path,s)
        assert git("hash-object",path).decode().strip()=="bc62bdfe847a7ca691e16c3a1fcf0ec418b4188a"
        windows_ack=CORE+"route4_win_ack.rs"
        assert git("hash-object",windows_ack).decode().strip()=="c41baf381731dd126909fdd27a1761d5f1759ddf"
        windows_multi_calibration(windows_ack)
        s=read(path)
        s=one(s,"let first=mode==ack::ORDINARY&&first_data_requested();",
                "let first=mode==ack::ORDINARY&&first_data_requested()&&!ack::ordinary_submit_selected();")
        write(path,s)
        if os.environ.get("WBD_M0_ORIGINAL_ROLLING_BUILD")=="1":
            rolling_windows(path)
            latch_windows(path)
        if os.environ.get("WBD_M0_ORIGINAL_COVER_ACK_BUILD")=="1":cover_ack_windows(path,windows_ack)
        if rolling_cover:rolling_cover_windows(path,windows_ack)
        scope={path,windows_ack}
        if frontier:
            flow=CORE+"flow.rs"
            frontier_windows(path,flow)
            scope.add(flow)
    else:
        path=CORE+"route4.rs";orig=CORE+"route4_origin.rs"
        P(orig).write_bytes(raw)
        s=read(path)
        where=s.index("pub(crate) fn finish(role:")
        # The module is a child of route4 (same exact inner parser/clock).
        s=s[:where]+"#[path = \"route4_origin.rs\"]\npub(crate) mod origin;\n\n"+s[where:]
        s=one(s,"if let Some(path)=binary_path(){ack_rx::finish(path);retry::stop(path);}",
               "if let Some(path)=binary_path(){origin::stop(path);ack_rx::finish(path);retry::stop(path);}")
        write(path,s)
        if rolling_cover:rolling_cover_linux(path,orig)

        conn=CORE+"pktkit/vtcp/conn.rs"
        edit(conn,[
            ("    native_waiting: bool,\n","    native_waiting: bool,\n    #[cfg(target_os=\"linux\")]\n    origin_diag_flow: u64,\n"),
            ("            native_waiting:false,\n","            native_waiting:false,\n            #[cfg(target_os=\"linux\")]\n            origin_diag_flow:0,\n"),
            ("        let wire = seg.marshal_payload(self.send_buf.as_ref().unwrap().peek_unsent(len));\n",
             "        let wire = seg.marshal_payload(self.send_buf.as_ref().unwrap().peek_unsent(len));\n"
             "        #[cfg(target_os=\"linux\")]\n        if self.cfg.native_owner_turn&&self.is_established()&&self.cfg.local_port==5402&&self.cfg.remote_port==54393&&crate::v4_rust_tcp::route4::origin::enabled(){\n"
             "            use crate::v4_rust_tcp::route4::origin;\n"
             "            if self.origin_diag_flow==0{self.origin_diag_flow=origin::issue_id();}\n"
             "            origin::fresh(self.origin_diag_flow,&wire);\n        }\n"),
            ("            acked = self.send_buf.as_mut().unwrap().acknowledge(ack);\n",
             "            acked = self.send_buf.as_mut().unwrap().acknowledge(ack);\n"
             "            #[cfg(target_os=\"linux\")]\n            if self.origin_diag_flow!=0{crate::v4_rust_tcp::route4::origin::advance(self.origin_diag_flow,ack);}\n"),
            ("        let (_, wait) = self.score.detect_loss(self.now, reo);\n",
             "        #[cfg(target_os=\"linux\")]\n        let (_, wait) = crate::v4_rust_tcp::route4::origin::rack_scope(self.origin_diag_flow,||self.score.detect_loss(self.now,reo));\n"
             "        #[cfg(not(target_os=\"linux\"))]\n        let (_, wait) = self.score.detect_loss(self.now, reo);\n"),
            ("        // The retransmission at a lowered MSS did not get through either.\n",
             "        #[cfg(target_os=\"linux\")]\n        if self.origin_diag_flow!=0&&self.is_established()&&self.snd_wnd!=0{\n"
             "            if let Some((seq,len,false))=self.score.head(self.send_mss() as u32){crate::v4_rust_tcp::route4::origin::rto(self.origin_diag_flow,seq,len);}\n"
             "        }\n        // The retransmission at a lowered MSS did not get through either.\n")
        ])
        score=CORE+"pktkit/vtcp/scoreboard.rs"
        edit(score,[("                        marked |= self.mark_lost(i);\n",
          "                        #[cfg(target_os=\"linux\")]\n                        {\n"
          "                            let s=&self.segs[i];let seq=self.seq_of(s.start);\n"
          "                            if seq==self.una&&!s.has(LOST)&&!s.has(SACKED)&&!s.has(NATIVE_PENDING)&&!s.has(RETRANS){\n"
          "                                crate::v4_rust_tcp::route4::origin::rack(seq,s.len() as u32,s.tsval);\n"
          "                            }\n                        }\n                        marked |= self.mark_lost(i);\n")])
        emb=RUST+"v4_embedded_go.rs"
        edit(emb,[
            ("    sparse_retry:Option<M0SparseRetry>,\n","    sparse_retry:Option<M0SparseRetry>,\n    origin_unique:bool,\n"),
            ("Self{sparse_retry:None,route4_ts:if crate::v4_rust_tcp::route4::witness()&&!crate::v4_rust_tcp::route4::retry::enabled(){",
             "Self{sparse_retry:None,origin_unique:false,route4_ts:if crate::v4_rust_tcp::route4::origin::enabled()||(crate::v4_rust_tcp::route4::witness()&&!crate::v4_rust_tcp::route4::retry::enabled()){"),
            ("                                if let Some(t)=native_clock_receipts[i].sparse_retry.as_mut(){\n",
             "                                native_clock_receipts[i].origin_unique=e.fec2_staged_pns.len()==prior_sources+1;\n"
             "                                if let Some(t)=native_clock_receipts[i].sparse_retry.as_mut(){\n"),
            ("    let sparse_submit=sparse_before.map(|a|(a,crate::v4_rust_tcp::route4::stamp()));\n",
             "    let original_submit=original_before.map(|a|(a,crate::v4_rust_tcp::route4::stamp()));\n"
             "    let sparse_submit=sparse_before.map(|a|(a,crate::v4_rust_tcp::route4::stamp()));\n"),
            ("    let sparse_before=(sparse&&native_clock_receipts.iter().any(|r|r.sparse_retry.is_some()))\n",
             "    let original_before=(crate::v4_rust_tcp::route4::origin::enabled()&&server_side&&fec_scope&&raw.route4_xsk_bound()&&native_clock_receipts.iter().any(|r|r.origin_unique))\n"
             "        .then(crate::v4_rust_tcp::route4::stamp);\n"
             "    let sparse_before=(sparse&&native_clock_receipts.iter().any(|r|r.sparse_retry.is_some()))\n"),
            ("        if let Some(times)=sparse_submit{\n",
             "        if let Some((begin,end))=original_submit{\n"
             "            for r in native_clock_receipts.iter().filter(|r|r.origin_unique&&r.copied&&r.sparse_retry.is_none()){\n"
             "                if let (Some(pn),Some(ts))=(r.pn,r.route4_ts){\n"
             "                    if ready_records.iter().take(copied).filter(|x|x.metadata().pn.0==pn.0).count()==1{\n"
             "                        crate::v4_rust_tcp::route4::origin::copy(generation,&r.header,r.len,ts,pn.0,begin,end);\n"
             "                    }\n                }\n            }\n        }\n        if let Some(times)=sparse_submit{\n")
        ])
        if rolling:
            edit(conn,[("origin::fresh(self.origin_diag_flow,&wire);",
                        "origin::fresh(self.origin_diag_flow,&wire,self.send_buf.as_ref().unwrap().una());")])
            edit(emb,[("""                let _=r.settle_sparse(generation,ready_records,copied,
                    fec_scope&&server_side&&raw.route4_xsk_bound(),times);""",
                       """                let exact=r.settle_sparse(generation,ready_records,copied,
                    fec_scope&&server_side&&raw.route4_xsk_bound(),times);
                if let (Some(pn),Some(ts))=(exact,r.route4_ts){
                    crate::v4_rust_tcp::route4::origin::retry_copy(generation,&r.header,r.len,ts,pn,times.1);
                }""")])
        if frontier:frontier_linux(emb,orig)
        scope={path,orig,conn,score,emb}
    scope|=retx_paths
    git("add","--",*sorted(scope))
    assert set(git("diff","--cached","--name-only").decode().splitlines())==scope
    git("diff","--cached","--check")
    tree=git("write-tree").decode().strip()
    fixed={"GIT_AUTHOR_NAME":"M0 CI","GIT_COMMITTER_NAME":"M0 CI","GIT_AUTHOR_EMAIL":"m0-ci@example.invalid",
          "GIT_COMMITTER_EMAIL":"m0-ci@example.invalid","GIT_AUTHOR_DATE":"1735689600 +0000","GIT_COMMITTER_DATE":"1735689600 +0000"}
    src=subprocess.run(["git","commit-tree",tree,"-p",ack.PINS[ROLE]["stock"],"-m","lab: original DATA exact witness "+ROLE],
                       check=True,env={**os.environ,**fixed},stdout=subprocess.PIPE,text=True).stdout.strip()
    git("checkout","--detach",src)
    info=manifest(src,tree,parent,ROLE)
    if candidate:info["retx_overlay_sha256"]=hashlib.sha256(retx).hexdigest()
    if rolling_cover:info["rolling_cover_witness"]="THREE_EDGE_WINDOWS_LATE_COPY_V1"
    if frontier:info["frontier_owner_witness"]="OWNER_ADVANCE_SAME_HEAD_NATIVE_COPY_V1"
    write(RUN_TEMP/"down-ack-source.json",json.dumps(info)+"\n")
    with open(os.environ["GITHUB_ENV"],"a",encoding="utf-8") as f:f.write("WBD_DOWN_ACK_SOURCE="+src+"\n")
    print("WBD_M0_ORIGINAL_DATA_EXACT_SOURCE "+json.dumps(manifest(src,tree,parent,ROLE)))
if ROLE=="verify":verify()
else:prepare()


