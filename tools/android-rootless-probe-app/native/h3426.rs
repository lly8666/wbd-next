use std::{ffi::c_char,os::fd::{FromRawFd,OwnedFd},time::{Duration,Instant}};
use wbd_platform::linux_virtual_tap::{OwnedVirtualTap,AttachError,Ready,Receive,Submit};

fn put16(b:&mut [u8],o:usize,n:u16){b[o..o+2].copy_from_slice(&n.to_be_bytes());}
fn u16at(b:&[u8],i:usize)->u16{u16::from_be_bytes([b[i],b[i+1]])}
fn checksum(b:&[u8])->u16{
    let mut sum=0u32;
    for x in b.chunks(2){sum+=u16::from_be_bytes([x[0],*x.get(1).unwrap_or(&0)]) as u32;}
    while sum>>16!=0{sum=(sum&65535)+(sum>>16);}
    !(sum as u16)
}
fn discover(seed:&[u8;10])->([u8;342],[u8;6],[u8;4]){
    let mut mac:[u8;6]=seed[..6].try_into().unwrap();mac[0]=(mac[0]&0xfc)|2;
    let xid:[u8;4]=seed[6..].try_into().unwrap();
    let mut f=[0u8;342];
    f[..6].fill(255);f[6..12].copy_from_slice(&mac);put16(&mut f,12,0x0800);
    f[14]=0x45;put16(&mut f,16,328);f[22]=64;f[23]=17;f[30..34].fill(255);
    let sum=checksum(&f[14..34]);put16(&mut f,24,sum);
    put16(&mut f,34,68);put16(&mut f,36,67);put16(&mut f,38,308);
    let d=&mut f[42..];d[0]=1;d[1]=1;d[2]=6;d[4..8].copy_from_slice(&xid);
    put16(d,10,0x8000);d[28..34].copy_from_slice(&mac);
    d[236..240].copy_from_slice(&[99,130,83,99]);d[240..244].copy_from_slice(&[53,1,1,255]);
    (f,mac,xid)
}
fn matched_offer(ip:&[u8],mac:&[u8;6],xid:&[u8;4])->Option<usize>{
    if ip.len()<20||ip[0]>>4!=4||ip[9]!=17||u16at(ip,6)&0x3fff!=0{return None}
    let h=(ip[0]&15) as usize*4;
    if h<20||h+8+240>ip.len()||checksum(&ip[..h])!=0{return None}
    let u=&ip[h..];
    if u16at(u,0)!=67||u16at(u,2)!=68||u16at(u,4) as usize!=u.len(){return None}
    let d=&u[8..];
    if d[0]!=2||d[1]!=1||d[2]!=6||&d[4..8]!=xid||&d[28..34]!=mac||d[236..240]!=[99,130,83,99]{return None}
    let mut i=240;
    while i<d.len(){
        let code=d[i];i+=1;
        if code==255{break} if code==0{continue} if i>=d.len(){return None}
        let n=d[i] as usize;i+=1;if i+n>d.len(){return None}
        if code==53&&n==1&&d[i]==2{return Some(u.len())}
        i+=n;
    }
    None
}
fn inspect(fd:OwnedFd,name:&str,seed:&[u8;10])->String{
    let mut tap=match OwnedVirtualTap::attach(fd,name,1500){
        Ok(t)=>t,
        Err(e)=>{
            let errno=match e{AttachError::GetInterface(x)|AttachError::DescriptorFlags(x)|AttachError::SetDescriptorFlags(x)=>x,_=>0};
            return format!(r#"{{"attach":"{:?}","attach_errno":{},"tungetiff_confirmed":false,"matched_offer":false,"owned_fd_closed":true}}"#,e,errno)
        }
    };
    let flags=tap.interface_flags();
    let (discover,mac,xid)=discover(seed);
    let mut buf=vec![0;tap.rx_capacity()];
    let end=Instant::now()+Duration::from_secs(12);let mut next=Instant::now();
    let mut accepted=0;let mut would_block=0;let mut frames=0;let mut ip_frames=0;let mut malformed=0;let mut offer=(0,0,0);
    let mut failure="NONE".to_owned();
    while Instant::now()<end{
        if Instant::now()>=next{
            // Exact standard Ethernet/IPv4 DHCP DISCOVER uses one contiguous write.
            match tap.submit_frame(&discover){
                Submit::Accepted=>accepted+=1,
                Submit::WouldBlock=>would_block+=1,
                Submit::Interrupted=>{},
                e=>{failure=format!("submit:{:?}",e);break}
            }
            next=Instant::now()+Duration::from_secs(2);
        }
        match tap.wait_ready(true,false,400){
            Ready::Timeout|Ready::Interrupted=>continue,
            Ready::Events{readable:true,error:false,hangup:false,invalid:false,..}=>{},
            e=>{failure=format!("poll:{:?}",e);break}
        }
        match tap.receive(&mut buf){
            Receive::Frame(f)=>{
                frames+=1;
                match f.ip_packet(){
                    Ok(Some(ip))=>{
                        ip_frames+=1;
                        if let Some(udp)=matched_offer(ip,&mac,&xid){offer=(f.bytes().len(),ip.len(),udp);break}
                    }
                    Ok(None)=>{},
                    Err(_)=>malformed+=1,
                }
            }
            Receive::WouldBlock=>would_block+=1,
            Receive::Interrupted=>{},
            Receive::Malformed(_)|Receive::OversizeOrTruncated=>malformed+=1,
            e=>{failure=format!("read:{:?}",e);break}
        }
    }
    tap.stop();
    format!(r#"{{"attach":"OK","tungetiff_confirmed":true,"interface_flags":{},"discover_frame_len":{},"accepted_writes":{},"would_block":{},"received_frames":{},"complete_ip_frames":{},"malformed_frames":{},"offer_frame_len":{},"offer_ip_len":{},"offer_udp_len":{},"matched_offer":{},"owned_fd_closed":true,"failure":"{}"}}"#,
        flags,discover.len(),accepted,would_block,frames,ip_frames,malformed,offer.0,offer.1,offer.2,offer.0>0,failure)
}
#[no_mangle]
pub unsafe extern "C" fn h3426_run(fd:i32,name:*const u8,name_len:usize,seed:*const u8,out:*mut c_char,cap:usize){
    // The C JNI bridge gives ownership on every valid invocation.
    let fd=unsafe{OwnedFd::from_raw_fd(fd)};
    let name=unsafe{std::slice::from_raw_parts(name,name_len)};
    let seed=unsafe{&*(seed as *const [u8;10])};
    let result=match std::str::from_utf8(name){Ok(name)=>inspect(fd,name,seed),Err(_)=>{drop(fd);r#"{"attach":"INVALID_UTF8","matched_offer":false,"owned_fd_closed":true}"#.to_owned()}};
    let bytes=result.as_bytes();
    if bytes.len()+1<=cap{
        unsafe{std::ptr::copy_nonoverlapping(bytes.as_ptr(),out.cast(),bytes.len());*out.add(bytes.len())=0;}
    }
}
