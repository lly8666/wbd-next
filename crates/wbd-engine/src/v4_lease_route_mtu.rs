//! H3281: actual authenticated Linux server lease-local /32 kernel route MTU.
//! Cold lifecycle only; no device/global MTU or per-packet subprocess.
//! Never use route replace: add exclusive, verify exact own tuple, then
//! remove the previous exact route. Existing foreign /32 routes fail closed.
use std::{collections::HashMap,io,net::Ipv4Addr,process::Command};
// Private numeric route protocol marker; not a BGP/OSPF built-in.
const PROTO:u32=242;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
struct Owned{generation:u32,mtu:u16,metric:u32}
trait Ops{
    fn list(&self,ip:[u8;4])->io::Result<Vec<String>>;
    fn add(&self,ip:[u8;4],r:Owned)->io::Result<()>;
    fn del(&self,ip:[u8;4],r:Owned)->io::Result<()>;
    fn matches(&self,line:&str,ip:[u8;4],r:Owned)->bool;
    fn direct_on_device(&self,line:&str,ip:[u8;4])->bool;
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum InstallResult{Owned,ForeignSameDevice}
fn err(msg:&str)->io::Error{io::Error::new(io::ErrorKind::Other,msg)}
fn dst(ip:[u8;4])->String{format!("{}/32",Ipv4Addr::from(ip))}
fn valid_lease_ip(ip:[u8;4])->bool{
    let a=Ipv4Addr::from(ip);
    !a.is_unspecified()&&!a.is_multicast()&&!a.is_loopback()&&!a.is_link_local()&&!a.is_broadcast()
}
// The Go server authenticates and provisions the actual lease inside its
// configured TUN prefix. Recheck the kernel's owned interface prefix, not
// an RFC1918 address class (CGNAT and admin-provisioned unicast are valid).
fn in_owned_prefix(ip:[u8;4],cidr:&str)->bool{
    let Some((addr,bits))=cidr.split_once('/')else{return false};
    let (Ok(addr),Ok(bits))=(addr.parse::<Ipv4Addr>(),bits.parse::<u32>())else{return false};
    if bits==0||bits>32{return false}
    let host=u32::from(Ipv4Addr::from(ip));let device=u32::from(addr);
    let mask=u32::MAX<<(32-bits);
    valid_lease_ip(ip)&&host!=device&&(host&mask)==(device&mask)&&
        (bits>=31||(host&!mask!=0&&host&!mask!=!mask))
}
struct Kernel{dev:String,ifindex:u32}
impl Kernel{
    fn new(dev:&str)->io::Result<Self>{
        // ScopedTunSink already owns TUNGETIFF; additionally ensure cold
        // route operations can't target a reused/renamed Linux interface.
        if dev.is_empty()||dev.len()>15||!dev.bytes().all(|x|x.is_ascii_alphanumeric()||b"_-.".contains(&x)){return Err(err("invalid owned TUN name"))}
        let ifindex=Self::read_index(dev)?;
        Ok(Self{dev:dev.to_owned(),ifindex})
    }
    fn read_index(dev:&str)->io::Result<u32>{
        std::fs::read_to_string(format!("/sys/class/net/{dev}/ifindex"))?.trim().parse().map_err(|_|err("owned TUN ifindex"))
    }
    fn device_mtu(&self)->io::Result<u16>{
        self.check()?;
        std::fs::read_to_string(format!("/sys/class/net/{}/mtu",self.dev))?.trim().parse().map_err(|_|err("owned TUN mtu"))
    }
    fn verify_lease_prefix(&self,ip:[u8;4])->io::Result<()>{
        let rows=self.exec(&["-4","-o","addr","show","dev",&self.dev])?;
        if rows.lines().any(|line|line.split_whitespace().collect::<Vec<_>>()
            .windows(2).any(|p|p[0]=="inet"&&in_owned_prefix(ip,p[1]))){Ok(())}
        else{Err(err("authenticated lease outside owned TUN subnet"))}
    }
    fn check(&self)->io::Result<()>{
        if self.ifindex!=0&&Self::read_index(&self.dev)?==self.ifindex{Ok(())}else{Err(err("owned TUN identity changed"))}
    }
    fn exec(&self,args:&[&str])->io::Result<String>{
        self.check()?;
        let o=Command::new("ip").args(args).output()?;
        if !o.status.success(){return Err(err("ip route kernel operation failed"))}
        String::from_utf8(o.stdout).map_err(|_|err("non-UTF8 route readback"))
    }
    fn mutate(&self,action:&str,ip:[u8;4],r:Owned)->io::Result<()>{
        let dest=dst(ip);let proto=PROTO.to_string();let metric=r.metric.to_string();let mtu=r.mtu.to_string();
        self.exec(&["-4","route",action,&dest,"table","main","dev",&self.dev,
            "proto",&proto,"scope","link","metric",&metric,"mtu",&mtu]).map(|_|())
    }
}
fn line_matches(line:&str,dev:&str,ip:[u8;4],r:Owned)->bool{
    let t:Vec<_>=line.split_whitespace().collect();
    let host=Ipv4Addr::from(ip).to_string();let prefix=dst(ip);
    if t.first().is_none_or(|v|*v!=host.as_str()&&*v!=prefix.as_str()){return false}
    // We own precisely a scope-link unicast route with these attrs.
    // No gateway, nexthop, src, encap, extra metrics or foreign options.
    let mut seen=[false;5];let mut i=1;
    while i<t.len(){
        let Some(value)=t.get(i+1)else{return false};
        let (slot,ok)=match t[i]{
            "dev"=>(0,*value==dev),
            "proto"=>(1,value.parse::<u32>()==Ok(PROTO)),
            "scope"=>(2,matches!(*value,"link"|"253")),
            "metric"=>(3,value.parse::<u32>()==Ok(r.metric)),
            "mtu"=>(4,value.parse::<u16>()==Ok(r.mtu)),
            _=>return false,
        };
        if !ok||seen[slot]{return false}
        seen[slot]=true;i+=2;
    }
    seen.into_iter().all(|x|x)
}
fn direct_on_device(line:&str,dev:&str,ip:[u8;4])->bool{
    let t:Vec<_>=line.split_whitespace().collect();
    let host=Ipv4Addr::from(ip).to_string();let prefix=dst(ip);
    if t.first().is_none_or(|v|*v!=host.as_str()&&*v!=prefix.as_str()){return false}
    if t.iter().any(|x|matches!(*x,"via"|"nexthop"|"nhid"|"encap"|"onlink"|"dead"|"linkdown")){return false}
    let devices=t.windows(2).filter(|p|p[0]=="dev").collect::<Vec<_>>();
    devices.len()==1&&devices[0][1]==dev
}
impl Ops for Kernel{
    fn list(&self,ip:[u8;4])->io::Result<Vec<String>>{
        let d=dst(ip);
        Ok(self.exec(&["-4","-o","-N","route","show","table","main","exact",&d])?.lines().filter(|s|!s.trim().is_empty()).map(str::to_owned).collect())
    }
    fn add(&self,ip:[u8;4],r:Owned)->io::Result<()>{self.mutate("add",ip,r)}
    fn del(&self,ip:[u8;4],r:Owned)->io::Result<()>{self.mutate("del",ip,r)}
    fn matches(&self,line:&str,ip:[u8;4],r:Owned)->bool{line_matches(line,&self.dev,ip,r)}
    fn direct_on_device(&self,line:&str,ip:[u8;4])->bool{direct_on_device(line,&self.dev,ip)}
}
struct LeaseRoutes<O>{
    ops:O,base_metric:u32,active:HashMap<[u8;4],Owned>,
    // A successful add is tracked even if subsequent readback/rollback fails.
    pending:HashMap<[u8;4],Owned>,
}
impl<O:Ops> LeaseRoutes<O>{
    fn new(ops:O,base_metric:u32)->Self{Self{ops,base_metric,active:HashMap::new(),pending:HashMap::new()}}
    fn exact(&self,ip:[u8;4],r:Owned,rows:&[String])->bool{rows.iter().any(|l|self.ops.matches(l,ip,r))}
    fn only(&self,ip:[u8;4],rows:&[String],rs:&[Owned])->bool{
        rows.len()==rs.len()&&rs.iter().all(|r|self.exact(ip,*r,rows))
    }
    // Exact del, no scope-wide delete. If an admin has removed/replaced
    // the exact owned route, relinquish its identity and leave theirs alone.
    fn remove_exact(&self,ip:[u8;4],r:Owned)->io::Result<()>{
        let rows=self.ops.list(ip)?;
        if !self.exact(ip,r,&rows){return Ok(())}
        self.ops.del(ip,r)?;
        if self.exact(ip,r,&self.ops.list(ip)?){return Err(err("owned route remained after delete"))}
        Ok(())
    }
    fn cleanup_pending(&mut self,ip:[u8;4])->io::Result<()>{
        if let Some(r)=self.pending.get(&ip).copied(){self.remove_exact(ip,r)?;self.pending.remove(&ip);}
        Ok(())
    }
    fn rollback(&mut self,ip:[u8;4],old:Option<Owned>){
        if self.cleanup_pending(ip).is_err(){return}
        // Only restore an old route if its prefix is entirely free. Never
        // overwrite a concurrent external route or claim it as ours.
        if let Some(r)=old{
            if let Ok(rows)=self.ops.list(ip){
                if rows.is_empty(){let _=self.ops.add(ip,r);}
            }
        }
    }
    fn install(&mut self,ip:[u8;4],generation:u32,mtu:u16)->io::Result<InstallResult>{
        if !valid_lease_ip(ip)||generation==0||!(576..=1500).contains(&mtu){return Err(err("invalid authenticated lease MTU"))}
        self.cleanup_pending(ip)?;
        let old=self.active.get(&ip).copied();
        if old.is_some_and(|r|r.generation>generation){return Err(err("stale lease route generation"))}
        let rows=self.ops.list(ip)?;
        let old_present=old.is_some_and(|r|self.only(ip,&rows,&[r]));
        if !rows.is_empty()&&!old_present{
            // Preserve a legitimate administrator-created direct /32 on
            // this exact owned TUN, including its MTU policy. Do not claim,
            // replace, or retire that external route; existing native
            // oversize handling remains responsible for the residual.
            if rows.iter().all(|line|self.ops.direct_on_device(line,ip)){
                if let Some(r)=old{self.remove_exact(ip,r)?;self.active.remove(&ip);}
                return Ok(InstallResult::ForeignSameDevice)
            }
            return Err(err("foreign /32 route on other path: not overwritten"))
        }
        if let Some(mut r)=old.filter(|r|old_present&&r.mtu==mtu){
            r.generation=generation;self.active.insert(ip,r);return Ok(InstallResult::Owned)
        }
        let metric=old.map_or(self.base_metric,|r|self.base_metric+u32::from(r.metric==self.base_metric));
        let next=Owned{generation,mtu,metric};
        self.ops.add(ip,next)?;
        self.pending.insert(ip,next);
        let verified=(||->io::Result<()>{
            let rows=self.ops.list(ip)?;
            if old_present{
                let previous=old.expect("checked old route");
                if !self.only(ip,&rows,&[previous,next]){return Err(err("lease route add readback mismatch"))}
                self.remove_exact(ip,previous)?;
            }else if !self.only(ip,&rows,&[next]){return Err(err("lease route initial readback mismatch"))}
            if !self.only(ip,&self.ops.list(ip)?,&[next]){return Err(err("lease route publication readback mismatch"))}
            Ok(())
        })();
        if let Err(e)=verified{self.rollback(ip,old.filter(|_|old_present));return Err(e)}
        self.pending.remove(&ip);
        self.active.insert(ip,next);
        Ok(InstallResult::Owned)
    }
    fn retire(&mut self,ip:[u8;4],generation:u32)->io::Result<()>{
        if let Some(r)=self.active.get(&ip).copied(){
            if r.generation==generation{self.remove_exact(ip,r)?;self.active.remove(&ip);}
        }
        // Never let a stale Stop remove the replacement (including its pending).
        if self.pending.get(&ip).is_some_and(|r|r.generation==generation){self.cleanup_pending(ip)?;}
        Ok(())
    }
    fn close(&mut self)->io::Result<()>{
        for ip in self.pending.keys().copied().collect::<Vec<_>>(){self.cleanup_pending(ip)?;}
        for (ip,generation) in self.active.iter().map(|(ip,r)|(*ip,r.generation)).collect::<Vec<_>>(){self.retire(ip,generation)?;}
        Ok(())
    }
}
pub(super) struct KernelLeaseMtu{routes:Option<LeaseRoutes<Kernel>>,router_generation:u32,foreign_conflicts:u64}
impl KernelLeaseMtu{
    pub(super) fn new(router_generation:u32)->Self{Self{routes:None,router_generation,foreign_conflicts:0}}
    pub(super) fn install(&mut self,dev:&str,ip:[u8;4],generation:u32,mtu:u16)->io::Result<()>{
        if self.routes.is_none(){
            let cookie=0x6000_0000|((std::process::id()^self.router_generation.rotate_left(7))&0x0fff_fffe);
            self.routes=Some(LeaseRoutes::new(Kernel::new(dev)?,cookie));
        }
        let routes=self.routes.as_mut().expect("route scope");
        if routes.ops.dev!=dev{return Err(err("shared TUN scope changed"))}
        routes.ops.verify_lease_prefix(ip)?;
        let effective=mtu.min(routes.ops.device_mtu()?);
        let result=routes.install(ip,generation,effective)?;
        match result{
            InstallResult::Owned=>eprintln!("H3281_LEASE_ROUTE_MTU_PUBLISHED lease={} generation={} mtu={} native_cap={}",Ipv4Addr::from(ip),generation,effective,mtu),
            InstallResult::ForeignSameDevice=>{
                self.foreign_conflicts=self.foreign_conflicts.saturating_add(1);
                eprintln!("H3281_LEASE_ROUTE_MTU_CONFLICT lease={} generation={} native_cap={} same_owned_device=true external_route_preserved=1 total={}",Ipv4Addr::from(ip),generation,mtu,self.foreign_conflicts);
            }
        }
        Ok(())
    }
    pub(super) fn has(&self,ip:[u8;4])->bool{
        self.routes.as_ref().is_some_and(|r|r.active.contains_key(&ip)||r.pending.contains_key(&ip))
    }
    pub(super) fn retire(&mut self,ip:[u8;4],generation:u32)->io::Result<()>{
        if let Some(routes)=self.routes.as_mut(){routes.retire(ip,generation)?;}
        Ok(())
    }
    pub(super) fn close(&mut self)->io::Result<()>{
        if let Some(routes)=self.routes.as_mut(){routes.close()?;}
        Ok(())
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use std::cell::{RefCell,Cell};
    #[derive(Default)]
    struct Fake{rows:RefCell<HashMap<[u8;4],Vec<String>>>,fail_add:Cell<bool>,fail_del:Cell<bool>}
    fn line(ip:[u8;4],r:Owned)->String{format!("{} dev tun1 proto {} scope link metric {} mtu {}",dst(ip),PROTO,r.metric,r.mtu)}
    impl Ops for Fake{
        fn list(&self,ip:[u8;4])->io::Result<Vec<String>>{Ok(self.rows.borrow().get(&ip).cloned().unwrap_or_default())}
        fn add(&self,ip:[u8;4],r:Owned)->io::Result<()>{
            if self.fail_add.replace(false){return Err(err("add failed"))}
            let mut rows=self.rows.borrow_mut();let v=rows.entry(ip).or_default();
            if v.iter().any(|l|l.contains(&format!("metric {} ",r.metric))){return Err(err("conflict"))}
            v.push(line(ip,r));Ok(())
        }
        fn del(&self,ip:[u8;4],r:Owned)->io::Result<()>{
            if self.fail_del.replace(false){return Err(err("del failed"))}
            if let Some(v)=self.rows.borrow_mut().get_mut(&ip){v.retain(|l|!self.matches(l,ip,r));}
            Ok(())
        }
        fn matches(&self,l:&str,ip:[u8;4],r:Owned)->bool{line_matches(l,"tun1",ip,r)}
        fn direct_on_device(&self,l:&str,ip:[u8;4])->bool{direct_on_device(l,"tun1",ip)}
    }
    #[test]
    fn leases_independent_and_stale_stop_preserves_published_successor(){
        let a=[10,66,0,2];let b=[10,66,0,3];
        let mut m=LeaseRoutes::new(Fake::default(),1234);
        m.install(a,1,1200).unwrap();m.install(b,2,1400).unwrap();
        m.install(a,3,1250).unwrap();
        m.retire(a,1).unwrap();
        assert_eq!(m.active[&a].mtu,1250);assert_eq!(m.active[&b].mtu,1400);
        assert!(m.install(a,2,1230).is_err());
        m.install(a,4,1250).unwrap();assert_eq!(m.active[&a].generation,4);
        m.close().unwrap();assert!(m.ops.list(a).unwrap().is_empty()&&m.ops.list(b).unwrap().is_empty());
    }
    #[test]
    fn foreign_routes_and_failed_transition_are_preserved(){
        let a=[10,66,0,2];let b=[10,66,0,3];
        let mut m=LeaseRoutes::new(Fake::default(),1234);
        let foreign=format!("{} dev ext proto 99 scope link metric 7 mtu 1400",dst(b));
        m.ops.rows.borrow_mut().insert(b,vec![foreign.clone()]);
        assert!(m.install(b,2,1320).is_err());assert_eq!(m.ops.list(b).unwrap(),vec![foreign.clone()]);
        m.install(a,1,1200).unwrap();let old=m.active[&a];
        m.ops.fail_add.set(true);assert!(m.install(a,3,1250).is_err());
        assert_eq!(m.ops.list(a).unwrap(),vec![line(a,old)]);
        m.ops.fail_del.set(true);assert!(m.install(a,3,1250).is_err());
        assert_eq!(m.ops.list(a).unwrap(),vec![line(a,old)]);
        assert_eq!(m.active[&a],old);
        // A foreign replacement is never removed by our old Stop.
        let same=format!("{} dev tun1 proto 99 scope link metric 7 mtu 1300",dst(a));
        m.ops.rows.borrow_mut().insert(a,vec![same.clone()]);
        assert_eq!(m.install(a,5,1100).unwrap(),InstallResult::ForeignSameDevice);
        m.retire(a,5).unwrap();assert_eq!(m.ops.list(a).unwrap(),vec![same]);
        let replacement=format!("{} dev ext proto 99 scope link metric {} mtu 1300",dst(a),old.metric);
        m.ops.rows.borrow_mut().insert(a,vec![replacement.clone()]);
        m.retire(a,1).unwrap();m.close().unwrap();
        assert_eq!(m.ops.list(a).unwrap(),vec![replacement]);assert_eq!(m.ops.list(b).unwrap(),vec![foreign]);
    }
    #[test]
    #[ignore="requires isolated Linux test netns with owned test device and CAP_NET_ADMIN"]
    fn real_kernel_routes_in_isolated_namespace(){
        let dev=std::env::var("H3281_TEST_DEV").expect("isolated netns test device");
        assert_eq!(dev,"wbdmtu-test");
        let a=[10,76,0,2];let b=[10,76,0,3];let foreign=[10,76,0,4];
        let mut m=KernelLeaseMtu::new(9);
        m.install(&dev,a,1,1200).unwrap();m.install(&dev,b,2,1400).unwrap();
        m.install(&dev,a,3,1250).unwrap();m.retire(a,1).unwrap();
        {
            let routes=m.routes.as_ref().unwrap();
            assert_eq!(routes.active[&a].mtu,1250);assert_eq!(routes.active[&b].mtu,1400);
            assert!(routes.only(a,&routes.ops.list(a).unwrap(),&[routes.active[&a]]));
            assert!(routes.only(b,&routes.ops.list(b).unwrap(),&[routes.active[&b]]));
            routes.ops.exec(&["-4","route","add",&dst(foreign),"dev",&dev,"proto","99","scope","link","metric","7","mtu","1300"]).unwrap();
        }
        let before=m.routes.as_ref().unwrap().ops.list(foreign).unwrap();
        m.install(&dev,foreign,4,1100).unwrap(); // external /32 same owned dev, unchanged
        m.retire(foreign,4).unwrap();m.close().unwrap();
        let routes=m.routes.as_ref().unwrap();
        assert!(routes.ops.list(a).unwrap().is_empty()&&routes.ops.list(b).unwrap().is_empty());
        assert_eq!(routes.ops.list(foreign).unwrap(),before);
        routes.ops.exec(&["-4","route","del",&dst(foreign),"dev",&dev,"proto","99","metric","7"]).unwrap();
    }
    #[test]
    fn valid_owned_unicast_not_restricted_to_rfc1918(){
        let mut m=LeaseRoutes::new(Fake::default(),1234);
        for a in [[100,64,0,2],[192,0,2,2],[10,66,0,2]]{
            assert_eq!(m.install(a,1,1200).unwrap(),InstallResult::Owned);
        }
        for a in [[0;4],[127,0,0,2],[169,254,0,2],[224,0,0,2],[255;4]]{
            assert!(m.install(a,1,1200).is_err());
            assert!(m.ops.list(a).unwrap().is_empty());
        }
        assert!(in_owned_prefix([100,64,0,2],"100.64.0.1/24"));
        assert!(!in_owned_prefix([100,64,0,1],"100.64.0.1/24"));
        assert!(!in_owned_prefix([100,64,0,0],"100.64.0.1/24"));
        assert!(!in_owned_prefix([100,64,0,255],"100.64.0.1/24"));
        assert!(!in_owned_prefix([100,64,1,2],"100.64.0.1/24"));
        assert!(in_owned_prefix([100,64,0,1],"100.64.0.0/31"));
        m.close().unwrap();
    }
    #[test]
    fn strict_owned_readback_rejects_gateway_and_wrong_metric(){
        let a=[10,66,0,2];let r=Owned{generation:1,mtu:1200,metric:1234};
        assert!(line_matches(&line(a,r),"tun1",a,r));
        assert!(!line_matches(&format!("{} via 10.0.0.1",line(a,r)),"tun1",a,r));
        assert!(!line_matches(&line(a,r).replace("metric 1234","metric 1235"),"tun1",a,r));
    }
}
