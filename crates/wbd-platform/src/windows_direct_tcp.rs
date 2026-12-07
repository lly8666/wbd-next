//! Native Windows physical TCP sockets, listener and readiness.
//! Business TCP relays are owned by the shared Rust TCP core; the kernel
//! listener is used by DNS/TCP. No separate business kernel relay.
#[cfg(target_os="windows")]
use std::io::ErrorKind;
#[cfg(target_os="windows")]
use std::net::{Ipv4Addr,SocketAddrV4,TcpStream,TcpListener};

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum DirectTcpError{
    InvalidUnderlay,
    SocketCreate(i32),
    SocketBind(i32),
    InterfaceOptionSet(i32),
    InterfaceOptionRead(i32),
    InterfaceOptionMismatch{requested:u32,observed:u32},
    SocketNonblocking(i32),
    SocketConnect(i32),
    PeerFailed,
    ListenerBind,
    RelayIo{stage:&'static str,code:i32},
    SocketEvent(i32),
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum ConnectProgress{Pending,Connected}

#[cfg(target_os="windows")]
mod win{
    use super::*;
    use std::ffi::c_void;
    use std::os::windows::io::{FromRawSocket,AsRawSocket,RawSocket};
    const AF_INET:i32=2;
    const SOCK_STREAM:i32=1;
    const IPPROTO_TCP:i32=6;
    const IP_UNICAST_IF:i32=31;
    const FIONBIO:i32=0x8004667eu32 as i32;
    const WSAEWOULDBLOCK:i32=10035;
    const WSAEINPROGRESS:i32=10036;
    const WSAEALREADY:i32=10037;
    const POLLERR:i16=0x0001;
    const POLLHUP:i16=0x0002;
    const POLLNVAL:i16=0x0004;
    const POLLWRNORM:i16=0x0010;
    // Exactly 16 manual-reset WinSock events: all sockets join one
    // original TX WaitForMultipleObjects, never a per-flow thread/event.
    pub const TCP_EVENT_SHARDS:usize=16;
    const FD_READ:i32=1;
    const FD_WRITE:i32=2;
    const FD_ACCEPT:i32=8;
    const FD_CONNECT:i32=16;
    const FD_CLOSE:i32=32;
    pub const EVENT_ACCEPT:i32=FD_ACCEPT|FD_CLOSE;
    pub const EVENT_CONNECT:i32=FD_READ|FD_WRITE|FD_CONNECT|FD_CLOSE;
    // Cold metrics observe the existing WinSock mask, never re-register it.
    pub const EVENT_READ:i32=FD_READ;
    pub const EVENT_WRITE:i32=FD_WRITE;
    pub const EVENT_CONNECTED:i32=FD_CONNECT;
    pub const EVENT_CLOSED:i32=FD_CLOSE;
    #[repr(C)]
    struct WsaNetworkEvents{mask:i32,errors:[i32;10]}

    #[repr(C)]
    struct WsaPollFd{socket:usize,events:i16,revents:i16}

    const INVALID_SOCKET:usize=usize::MAX;
    #[repr(C)]
    struct SockAddrIn{
        family:u16,port:u16,address:u32,zero:[u8;8],
    }
    impl SockAddrIn{
        fn new(addr:Ipv4Addr,port:u16)->Self{
            Self{family:AF_INET as u16,port:port.to_be(),
                address:u32::from_ne_bytes(addr.octets()),zero:[0;8]}
        }
    }
    #[link(name="ws2_32")]
    extern "system" {
        fn socket(af:i32,kind:i32,proto:i32)->usize;
        fn closesocket(s:usize)->i32;
        fn bind(s:usize,name:*const c_void,len:i32)->i32;
        fn connect(s:usize,name:*const c_void,len:i32)->i32;
        fn ioctlsocket(s:usize,cmd:i32,arg:*mut u32)->i32;
        fn setsockopt(s:usize,level:i32,opt:i32,p:*const i8,len:i32)->i32;
        fn getsockopt(s:usize,level:i32,opt:i32,p:*mut i8,len:*mut i32)->i32;
        fn WSAGetLastError()->i32;
        fn WSAPoll(fds:*mut WsaPollFd,count:u32,timeout_ms:i32)->i32;
        fn WSACreateEvent()->usize;
        fn WSACloseEvent(handle:usize)->i32;
        fn WSAResetEvent(handle:usize)->i32;
        fn WSAEventSelect(s:usize,event:usize,events:i32)->i32;
        fn WSAEnumNetworkEvents(s:usize,event:usize,out:*mut WsaNetworkEvents)->i32;
    }
    struct SocketGuard(usize);
    impl Drop for SocketGuard{
        fn drop(&mut self){if self.0!=INVALID_SOCKET{unsafe{closesocket(self.0);}}}
    }
    impl SocketGuard{
        fn disown(&mut self)->RawSocket{
            let v=self.0;
            self.0=INVALID_SOCKET;
            v as RawSocket
        }
    }
    fn last()->i32{unsafe{WSAGetLastError()}}
    /// An accepted application RST must not turn into an orderly kernel FIN.
    /// Windows struct linger consists of two unsigned shorts.
    pub fn set_abortive_close(stream:&TcpStream)->std::io::Result<()>{
        let linger=[1u16,0u16];
        let rc=unsafe{setsockopt(stream.as_raw_socket() as usize,0xffff,0x0080,
            linger.as_ptr().cast(),4)};
        if rc==0{Ok(())}else{Err(std::io::Error::from_raw_os_error(last()))}
    }
    /// Shared wake shards, not one event or thread per flow. The original
    /// Rust TX owns all 16 event handles and polls socket events only for
    /// the signaled shard. Drop comes after owned sockets close.
    pub struct SocketReadiness{events:Vec<usize>}
    impl SocketReadiness{
        pub fn new()->Result<Self,DirectTcpError>{
            let mut this=Self{events:Vec::with_capacity(TCP_EVENT_SHARDS)};
            for _ in 0..TCP_EVENT_SHARDS{
                let event=unsafe{WSACreateEvent()};
                if event==0||event==usize::MAX{
                    return Err(DirectTcpError::SocketEvent(last()))
                }
                this.events.push(event);
            }
            Ok(this)
        }
        pub fn handles(&self)->&[usize]{&self.events}
        pub fn shard(port:u16)->usize{usize::from(port)%TCP_EVENT_SHARDS}
        pub fn watch(&self,socket:usize,shard:usize,events:i32)
            ->Result<(),DirectTcpError>{
            if shard>=TCP_EVENT_SHARDS||socket==usize::MAX{
                return Err(DirectTcpError::SocketEvent(-1))
            }
            if unsafe{WSAEventSelect(socket,self.events[shard],events)}!=0{
                return Err(DirectTcpError::SocketEvent(last()))
            }
            Ok(())
        }
        /// The first socket of a signaled shard atomically resets the
        /// shard event while acknowledging its own recorded WinSock flags.
        /// Remaining sockets use a NULL event to avoid resetting a new
        /// wake in the middle of the scan. No lost FD_READ/FD_ACCEPT edges.
        pub fn take(&self,socket:usize,shard:usize,reset:bool)
            ->Result<i32,DirectTcpError>{
            self.take_with_error(socket,shard,reset).map(|(mask,_)|mask)
        }
        /// Preserve the actual per-event error for the Rust Direct endpoint.
        /// EnumNetworkEvents consumes this record, so SO_ERROR alone is insufficient.
        pub fn take_with_error(&self,socket:usize,shard:usize,reset:bool)
            ->Result<(i32,i32),DirectTcpError>{
            let mut item=WsaNetworkEvents{mask:0,errors:[0;10]};
            let event=if reset{self.events[shard]}else{0};
            if unsafe{WSAEnumNetworkEvents(socket,event,&mut item)}!=0{
                return Err(DirectTcpError::SocketEvent(last()))
            }
            let error=item.errors.iter().enumerate()
                .find(|(i,e)|item.mask&(1i32<<i)!=0&&**e!=0)
                .map_or(0,|(_,e)|*e);
            Ok((item.mask,error))
        }
        pub fn clear_unused(&self,shard:usize)->Result<(),DirectTcpError>{
            if unsafe{WSAResetEvent(self.events[shard])}==0{
                return Err(DirectTcpError::SocketEvent(last()))
            }
            Ok(())
        }
        pub fn is_accept(mask:i32)->bool{mask&FD_ACCEPT!=0}
    }
    impl Drop for SocketReadiness{
        fn drop(&mut self){for &event in &self.events{
            unsafe{WSACloseEvent(event);}
        }}
    }
    /// One owned physical socket. Its remote is always the real DNS A/IP
    /// selected by current-generation Direct policy, NEVER its FakeIP.
    /// connect() is nonblocking: caller's one Rust readiness worker polls
    /// completion using poll_connected; no per-flow threads/dial timeouts.
    pub struct PhysicalTcpSocket{
        stream:TcpStream,
        remote:SocketAddrV4,
        source:Ipv4Addr,
        ifindex:u32,
        progress:ConnectProgress,
    }
    impl PhysicalTcpSocket{
        pub fn start(source:Ipv4Addr,ifindex:u32,real:SocketAddrV4)
            ->Result<Self,DirectTcpError>{
            if ifindex==0||ifindex==u32::MAX||source.is_unspecified()||
                source.is_loopback()||source.is_multicast()||source.is_broadcast()||
                real.ip().is_loopback()||real.ip().is_unspecified()||
                real.ip().is_multicast()||real.port()==0{
                return Err(DirectTcpError::InvalidUnderlay)
            }
            let raw=unsafe{socket(AF_INET,SOCK_STREAM,IPPROTO_TCP)};
            if raw==INVALID_SOCKET{
                return Err(DirectTcpError::SocketCreate(last()))
            }
            let mut guard=SocketGuard(raw);
            let nindex=ifindex.to_be();
            let rc=unsafe{setsockopt(raw,0,IP_UNICAST_IF,
                (&nindex as *const u32).cast(),4)};
            if rc!=0{return Err(DirectTcpError::InterfaceOptionSet(last()))}
            // WinSock IPv4 IP_UNICAST_IF SET uses network-order index,
            // GET returns host-order DWORD (verified by H1703 UDP Win32).
            let mut got=0u32;let mut size=4i32;
            let rc=unsafe{getsockopt(raw,0,IP_UNICAST_IF,
                (&mut got as *mut u32).cast(),&mut size)};
            if rc!=0{return Err(DirectTcpError::InterfaceOptionRead(last()))}
            if size!=4||got!=ifindex{
                return Err(DirectTcpError::InterfaceOptionMismatch{
                    requested:ifindex,observed:got})
            }
            let local=SockAddrIn::new(source,0);
            let rc=unsafe{bind(raw,(&local as *const SockAddrIn).cast(),16)};
            if rc!=0{return Err(DirectTcpError::SocketBind(last()))}
            let mut nonblocking=1u32;
            let rc=unsafe{ioctlsocket(raw,FIONBIO,&mut nonblocking)};
            if rc!=0{return Err(DirectTcpError::SocketNonblocking(last()))}
            let dst=SockAddrIn::new(*real.ip(),real.port());
            let rc=unsafe{connect(raw,(&dst as *const SockAddrIn).cast(),16)};
            let progress=if rc==0{ConnectProgress::Connected}else{
                let code=last();
                if code==WSAEWOULDBLOCK||code==WSAEINPROGRESS||code==WSAEALREADY{
                    ConnectProgress::Pending
                }else{return Err(DirectTcpError::SocketConnect(code))}
            };
            // After the nonblocking connect result, std owns CloseSocket.
            let stream=unsafe{TcpStream::from_raw_socket(guard.disown())};
            Ok(Self{stream,remote:real,source,ifindex,progress})
        }
        pub fn raw_socket(&self)->usize{self.stream.as_raw_socket() as usize}
        pub fn peer(&self)->SocketAddrV4{self.remote}
        /// A Wintun-bound internal Tunnel DNS TCP socket is registered
        /// by original Rust TX before its next Wintun packet quantum.
        /// This is the actual WinSock assigned source port, not a guess.
        pub fn local_port(&self)->Result<u16,DirectTcpError>{
            match self.stream.local_addr(){
                Ok(std::net::SocketAddr::V4(addr)) if addr.port()!=0=>
                    Ok(addr.port()),
                _=>Err(DirectTcpError::PeerFailed),
            }
        }
        pub fn underlay(&self)->(Ipv4Addr,u32){(self.source,self.ifindex)}
        pub fn progress(&self)->ConnectProgress{self.progress}
        pub fn poll_connected(&mut self)->Result<ConnectProgress,DirectTcpError>{
            if self.progress==ConnectProgress::Connected{
                return Ok(self.progress)
            }
            // WinSock nonblocking connect(): getpeername/peer_addr alone is
            // not a write-ready guarantee. Wait for FD_WRITE then inspect
            // SO_ERROR via take_error, as specified by Microsoft WSAPoll.
            // The worker schedules this bounded ZERO-timeout check only
            // while a new Direct socket is pending; never on ordinary DATA.
            let mut fd=WsaPollFd{
                socket:self.stream.as_raw_socket() as usize,
                events:POLLWRNORM,revents:0,
            };
            let rc=unsafe{WSAPoll(&mut fd,1,0)};
            if rc<0{return Err(DirectTcpError::SocketConnect(last()))}
            if rc==0{return Ok(ConnectProgress::Pending)}
            let os_error=self.stream.take_error().map_err(|e|DirectTcpError::RelayIo{
                stage:"connect_take_error",code:e.raw_os_error().unwrap_or(-1)})?;
            if os_error.is_some()||
               fd.revents&(POLLERR|POLLHUP|POLLNVAL)!=0{
                return Err(DirectTcpError::PeerFailed)
            }
            if fd.revents&POLLWRNORM==0{return Ok(ConnectProgress::Pending)}
            match self.stream.peer_addr(){
                Ok(std::net::SocketAddr::V4(addr)) if addr==self.remote=>{
                    self.progress=ConnectProgress::Connected;
                    Ok(self.progress)
                }
                Ok(_)=>Err(DirectTcpError::PeerFailed),
                Err(e) if matches!(e.kind(),ErrorKind::WouldBlock|
                    ErrorKind::NotConnected)=>Ok(ConnectProgress::Pending),
                Err(_)=>Err(DirectTcpError::PeerFailed),
            }
        }
        /// Must be called only after poll_connected returned Connected.
        pub fn into_connected_stream(self)->Result<TcpStream,DirectTcpError>{
            if self.progress!=ConnectProgress::Connected{
                return Err(DirectTcpError::PeerFailed)
            }
            Ok(self.stream)
        }
    }
    /// One current generation owned /32 Windows kernel listener. The
    /// caller must install exactly one synthetic-peer route and NAT key
    /// mapping; it cannot receive arbitrary raw Wintun TCP packets.
    pub fn open_kernel_tcp_listener(owned_lease:Ipv4Addr)
        ->Result<TcpListener,DirectTcpError>{
        if owned_lease.is_loopback()||owned_lease.is_unspecified(){
            return Err(DirectTcpError::InvalidUnderlay)
        }
        let listener=TcpListener::bind(SocketAddrV4::new(owned_lease,0))
            .map_err(|_|DirectTcpError::ListenerBind)?;
        listener.set_nonblocking(true).map_err(|_|DirectTcpError::ListenerBind)?;
        Ok(listener)
    }
    #[cfg(test)]
    mod tests{
        use super::*;
        #[test]
        fn plan029_tcp_selected_kernel_backend_never_unbound_or_loopback_escape(){
            assert!(matches!(PhysicalTcpSocket::start(
                Ipv4Addr::new(10,1,0,2),0,
                SocketAddrV4::new(Ipv4Addr::new(8,8,8,8),443)),
                Err(DirectTcpError::InvalidUnderlay)));
            assert!(matches!(PhysicalTcpSocket::start(
                Ipv4Addr::LOCALHOST,8,
                SocketAddrV4::new(Ipv4Addr::new(8,8,8,8),443)),
                Err(DirectTcpError::InvalidUnderlay)));
            assert!(matches!(PhysicalTcpSocket::start(
                Ipv4Addr::new(10,1,0,2),8,
                SocketAddrV4::new(Ipv4Addr::LOCALHOST,443)),
                Err(DirectTcpError::InvalidUnderlay)));
        }
    }
}
#[cfg(target_os="windows")]
pub use win::{PhysicalTcpSocket,open_kernel_tcp_listener,SocketReadiness,TCP_EVENT_SHARDS,set_abortive_close,
    EVENT_ACCEPT,EVENT_CONNECT,EVENT_READ,EVENT_WRITE,
    EVENT_CONNECTED,EVENT_CLOSED};

#[cfg(all(test,target_os="windows"))]
mod readiness_tests{
    use super::*;
    #[test]
    fn sharded_socket_readiness_bounds_fixed_wait_handles_and_ports(){
        #[cfg(target_os="windows")]
        {
            use super::win::{SocketReadiness,TCP_EVENT_SHARDS};
            assert_eq!(TCP_EVENT_SHARDS,16);
            assert_eq!(SocketReadiness::shard(0),0);
            assert_eq!(SocketReadiness::shard(16),0);
            assert_eq!(SocketReadiness::shard(17),1);
            let event=SocketReadiness::new().unwrap();
            assert_eq!(event.handles().len(),TCP_EVENT_SHARDS);
            assert!(event.handles().iter().all(|handle|*handle!=0));
        }
    }
    /// Actual 128 Windows loopback kernel socket pairs with only two
    /// readable, both sharing ONE manual-reset event. Enumerating the first
    /// socket and resetting the group MUST NOT erase the second socket's
    /// recorded FD_READ or force per-idle-flow polling.
    #[cfg(target_os="windows")]
    #[test]
    fn plan029_sharded_wsa_128_idle_two_active_same_event_no_lost_read(){
        use std::io::{Read,Write};
        use std::os::windows::io::AsRawSocket;
        use crate::windows_native_io::{wait_ready,WaitResult};
        let listener=TcpListener::bind((Ipv4Addr::LOCALHOST,0)).unwrap();
        let events=SocketReadiness::new().unwrap();
        let mut sockets=Vec::with_capacity(128);
        for i in 0..128{
            let client=TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            let (server,_)=listener.accept().unwrap();
            // FD_READ | FD_CLOSE: no false initial FD_WRITE storms for 128
            // genuinely idle connections. This is one owned event group.
            events.watch(server.as_raw_socket() as usize,
                i%TCP_EVENT_SHARDS,1|32).unwrap();
            sockets.push((client,server));
        }
        assert_eq!(wait_ready(events.handles(),0).unwrap(),WaitResult::Timeout);
        // Ports 15 and 31 share shard15 while 126 other sockets are idle.
        sockets[15].0.write_all(b"A").unwrap();
        sockets[31].0.write_all(b"B").unwrap();
        assert_eq!(wait_ready(events.handles(),3000).unwrap(),
            WaitResult::Ready(15));
        let mut seen=Vec::new();
        let mut first=true;
        for i in (0..128).filter(|i|i%TCP_EVENT_SHARDS==15){
            let flags=events.take(sockets[i].1.as_raw_socket() as usize,
                15,first).unwrap();
            first=false;
            if flags&1!=0{seen.push(i)}
        }
        assert_eq!(seen,[15,31]);
        let mut reply=[0u8;1];
        sockets[15].1.read_exact(&mut reply).unwrap();
        assert_eq!(reply[0],b'A');
        sockets[31].1.read_exact(&mut reply).unwrap();
        assert_eq!(reply[0],b'B');
        // All socket RAII closes before the event group; no thread or
        // extra Wintun owner was introduced by this test.
    }
}
