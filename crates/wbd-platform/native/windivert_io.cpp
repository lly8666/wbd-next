// H3310: scoped WinDivert 2.2 NETWORK L3 carrier. No link-layer shim.
// The API ABI below is the public WinDivert 2.2 ABI (windivert.h, v2.2.2).
// Dynamic loading avoids an import-library/SDK dependency. Distribution
// supplies the pinned official DLL and signed kernel driver beside the application.
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <winsock2.h>
#include <ws2tcpip.h>
#include <windows.h>
#include <iphlpapi.h>
#include <netioapi.h>
#include <array>
#include <atomic>
#include <cstdint>
#include <cstddef>
#include <cstdio>
#include <cstring>
#include <memory>
#include <string>
#include <algorithm>
#include <utility>

namespace {
constexpr size_t Chunk=4096, TxMax=16, RxMax=32, PortMax=16;
constexpr UINT64 RecvOnly=4, SendOnly=8;
constexpr UINT32 Outbound=1u<<17, IPv6=1u<<20, IPChecksum=1u<<21, TCPChecksum=1u<<22, UDPChecksum=1u<<23;
struct alignas(8) Address {
    INT64 timestamp;
    UINT32 flags, reserved;
    union { struct { UINT32 ifindex, subindex; } network; UINT8 data[64]; };
};
static_assert(sizeof(Address)==80 && offsetof(Address,network)==16,"WinDivert 2.2 address ABI");
using Open=HANDLE(*)(const char*,int,INT16,UINT64);
using RecvEx=BOOL(*)(HANDLE,void*,UINT,UINT*,UINT64,Address*,UINT*,OVERLAPPED*);
using SendEx=BOOL(*)(HANDLE,const void*,UINT,UINT*,UINT64,const Address*,UINT,OVERLAPPED*);
using Close=BOOL(*)(HANDLE);
using GetParam=BOOL(*)(HANDLE,int,UINT64*);
struct Api {
    HMODULE dll{};
    Open open{}; RecvEx recv{}; SendEx send{}; Close close{}; GetParam get{};
    ~Api(){if(dll)FreeLibrary(dll);}
    bool load(){
        // The executable's directory is explicit; never search the current
        // directory or PATH for a privileged injection DLL.
        std::array<wchar_t,32768> path{};
        DWORD n=GetModuleFileNameW(nullptr,path.data(),DWORD(path.size()));
        if(!n||n>=path.size())return false;
        std::wstring file(path.data(),n);
        auto slash=file.find_last_of(L"\\/");
        if(slash==std::wstring::npos)return false;
        file.resize(slash+1);
        std::wstring optional=file+L"drivers\\windivert\\WinDivert.dll";
        DWORD attrs=GetFileAttributesW(optional.c_str());
        if(attrs!=INVALID_FILE_ATTRIBUTES)file=std::move(optional);
        else {
            DWORD e=GetLastError();
            if(e!=ERROR_FILE_NOT_FOUND&&e!=ERROR_PATH_NOT_FOUND)return false;
            file+=L"WinDivert.dll";
        }
        dll=LoadLibraryExW(file.c_str(),nullptr,LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR|LOAD_LIBRARY_SEARCH_SYSTEM32);
        if(!dll)return false;
        open=reinterpret_cast<Open>(GetProcAddress(dll,"WinDivertOpen"));
        recv=reinterpret_cast<RecvEx>(GetProcAddress(dll,"WinDivertRecvEx"));
        send=reinterpret_cast<SendEx>(GetProcAddress(dll,"WinDivertSendEx"));
        close=reinterpret_cast<Close>(GetProcAddress(dll,"WinDivertClose"));
        get=reinterpret_cast<GetParam>(GetProcAddress(dll,"WinDivertGetParam"));
        if(!(open&&recv&&send&&close&&get))return false;
        // Official DLL uses per-OS-thread TLS events. Unloading it on each
        // handshake generation can strand events on persistent Go threads.
        // Pin the verified module for process lifetime; native handles and
        // all per-generation buffers still close normally.
        HMODULE pinned=nullptr;
        return GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS|GET_MODULE_HANDLE_EX_FLAG_PIN,
            reinterpret_cast<LPCWSTR>(dll),&pinned)!=FALSE;
    }
};
struct Scope {
    Api api;
    UINT32 index{}; int family{};
    std::array<uint8_t,16> local{},peer{};
    UINT16 peerPort{};
    std::array<UINT16,PortMax> ports{};
    size_t portCount{}; // immutable after cold open; shared by RX and TX
    std::atomic<bool> fatal{false};
    uint64_t rxReceived{},rxBytes{},rxBatches{}; // RX owner only
    bool has(UINT16 p) const {
        if(!p)return false;
        for(size_t i=0;i<portCount;++i)if(ports[i]==p)return true;
        return false;
    }
    bool route_matches() const {
        SOCKADDR_INET src{},dst{},best{};MIB_IPFORWARD_ROW2 route{};
        if(family==4){
            src.Ipv4.sin_family=dst.Ipv4.sin_family=AF_INET;
            memcpy(&src.Ipv4.sin_addr,local.data(),4);memcpy(&dst.Ipv4.sin_addr,peer.data(),4);
        }else{
            src.Ipv6.sin6_family=dst.Ipv6.sin6_family=AF_INET6;
            memcpy(&src.Ipv6.sin6_addr,local.data(),16);memcpy(&dst.Ipv6.sin6_addr,peer.data(),16);
        }
        // NETWORK outbound injection ignores Address.Network.IfIdx. Verify
        // Windows actually routes the selected source/peer on this adapter;
        // route ownership/watcher remains in the caller for live changes.
        DWORD actual=0;
        // GetBestRoute2 requires a nonzero InterfaceIndex/LUID. First
        // independently verify the ordinary destination route (not forced).
        if(GetBestInterfaceEx(reinterpret_cast<sockaddr*>(&dst),&actual)!=NO_ERROR||actual!=index)return false;
        return GetBestRoute2(nullptr,index,&src,&dst,0,&route,&best)==NO_ERROR&&route.InterfaceIndex==index;
    }
    void fail(const char* why,DWORD error){
        if(!fatal.exchange(true))fprintf(stderr,"WBD_DIVERT_FATAL operation=%s error=%lu\n",why,(unsigned long)error);
    }
};
static size_t packet_length(const uint8_t* p,size_t cap){
    if(cap<20)return 0;
    if((p[0]>>4)==4){
        size_t ihl=(p[0]&15u)*4u, len=(size_t(p[2])<<8)|p[3];
        return ihl>=20&&len>=ihl&&len<=cap?len:0;
    }
    if((p[0]>>4)==6&&cap>=40){
        size_t len=40+((size_t(p[4])<<8)|p[5]);
        return len>40&&len<=cap?len:0;
    }
    return 0;
}
static bool valid_tx(const Scope& s,const uint8_t* p,size_t len){
    if(packet_length(p,len)!=len||len>Chunk||int(p[0]>>4)!=s.family)return false;
    size_t off=0;
    if(s.family==4){
        off=(p[0]&15u)*4u;
        if(p[9]!=6||(p[6]&0x3f)||p[7]||memcmp(p+12,s.local.data(),4)||memcmp(p+16,s.peer.data(),4))return false;
    }else{
        off=40;
        if(p[6]!=6||memcmp(p+8,s.local.data(),16)||memcmp(p+24,s.peer.data(),16))return false;
    }
    if(len<off+20||size_t(p[off+12]>>4)*4<20||off+size_t(p[off+12]>>4)*4>len)return false;
    UINT16 sport=UINT16((UINT16(p[off])<<8)|p[off+1]),dport=UINT16((UINT16(p[off+2])<<8)|p[off+3]);
    return s.has(sport)&&dport==s.peerPort;
}
struct Frame { const uint8_t* data; size_t len; };
struct Rx {
    std::shared_ptr<Scope> scope;
    HANDLE h{INVALID_HANDLE_VALUE}, event{};
    OVERLAPPED ov{};
    // Enough for a full ready quantum of ordinary max-size WBD packets.
    std::array<uint8_t,RxMax*Chunk> packets{};
    std::array<Address,RxMax> addresses{};
    UINT addrLen{}, received{};
    std::array<Frame,RxMax> frames{};
    size_t first{}, count{};
    bool pending{}, complete{};
    size_t borrowed{};
    uint64_t borrowedTotal{},releasedTotal{},waits{};
    explicit Rx(std::shared_ptr<Scope> s):scope(std::move(s)){}
    ~Rx(){
        if(h!=INVALID_HANDLE_VALUE){
            if(pending){
                // The buffer and OVERLAPPED must remain alive through cancel.
                CancelIoEx(h,&ov);
                DWORD bytes=0;GetOverlappedResult(h,&ov,&bytes,TRUE);
            }
            scope->api.close(h);
        }
        if(event)CloseHandle(event);
    }
    bool open(const char* filter){
        event=CreateEventW(nullptr,TRUE,FALSE,nullptr);
        if(!event)return false;
        h=scope->api.open(filter,0,0,RecvOnly);
        if(h==INVALID_HANDLE_VALUE){fprintf(stderr,"WBD_DIVERT_RX_OPEN_FAILED ports=%zu error=%lu\n",scope->portCount,(unsigned long)GetLastError());return false;}
        UINT64 major=0,minor=0;
        // WinDivert param VERSION_MAJOR=3, VERSION_MINOR=4.
        if(!scope->api.get(h,3,&major)||!scope->api.get(h,4,&minor)||major!=2||minor!=2)return false;
        return arm();
    }
    bool arm(){
        if(pending||complete||first<count)return true;
        ResetEvent(event);ov={};ov.hEvent=event;
        addrLen=UINT(sizeof(addresses));received=0;
        BOOL ok=scope->api.recv(h,packets.data(),UINT(packets.size()),&received,0,addresses.data(),&addrLen,&ov);
        if(ok){complete=true;SetEvent(event);return true;}
        DWORD e=GetLastError();
        if(e==ERROR_IO_PENDING){pending=true;return true;}
        scope->fail("recv-arm",e);return false;
    }
    bool collect(){
        if(first<count)return true;
        if(pending){
            if(!HasOverlappedIoCompleted(&ov))return true;
            DWORD bytes=0;
            if(!GetOverlappedResult(h,&ov,&bytes,FALSE)){
                DWORD err=GetLastError();
                if(err==ERROR_IO_INCOMPLETE)return true;
                pending=false;scope->fail("recv-complete",err);return false;
            }
            pending=false;complete=true;received=bytes;
        }
        if(!complete)return true;
        complete=false;first=count=0;
        if(!addrLen||addrLen%sizeof(Address)||addrLen>sizeof(addresses)||!received||received>packets.size()){
            scope->fail("recv-batch-size",ERROR_INVALID_DATA);return false;
        }
        size_t off=0,n=addrLen/sizeof(Address);
        for(size_t i=0;i<n;++i){
            const auto& a=addresses[i];
            size_t len=packet_length(packets.data()+off,received-off);
            if(!len||a.network.ifindex!=scope->index||(a.flags&Outbound)||
                bool(a.flags&IPv6)!=(scope->family==6)){
                scope->fail("recv-batch-layout",ERROR_INVALID_DATA);return false;
            }
            frames[i]={packets.data()+off,len};off+=len;
        }
        if(off!=received){scope->fail("recv-batch-tail",ERROR_INVALID_DATA);return false;}
        count=n;++scope->rxBatches;scope->rxReceived+=n;scope->rxBytes+=received;return true;
    }
    int borrow(Frame* out,size_t max){
        if(scope->fatal||borrowed||!out||!max||max>RxMax)return -1;
        if(!collect())return -1;
        // Open and final release already arm the sole pending request.
        // When no batch is ready, the existing event is the wait source.
        if(first==count)return 0;
        borrowed=std::min(max,count-first);
        memcpy(out,frames.data()+first,borrowed*sizeof(Frame));
        borrowedTotal+=borrowed;return int(borrowed);
    }
    bool release(){
        if(!borrowed)return false;
        first+=borrowed;releasedTotal+=borrowed;borrowed=0;
        if(first==count){
            first=count=0;
            return arm();
        }
        return true;
    }
    int events(uintptr_t* out,size_t capacity){
        if(scope->fatal||borrowed||!out||!capacity||!arm())return -1;
        // A ready batch leaves the manual event signaled until release.
        out[0]=reinterpret_cast<uintptr_t>(event);
        return 1;
    }
};
struct Tx {
    std::shared_ptr<Scope> scope;
    HANDLE h{INVALID_HANDLE_VALUE};
    std::array<std::array<uint8_t,Chunk>,TxMax> slots{};
    std::array<uint8_t,TxMax*Chunk> packed{};
    std::array<Address,TxMax> addresses{};
    uint64_t copiedTotal{},copiedBytes{},calls{},uncertain{},uncertainCalls{};
    explicit Tx(std::shared_ptr<Scope> s):scope(std::move(s)){}
    ~Tx(){if(h!=INVALID_HANDLE_VALUE)scope->api.close(h);}
    bool open(){
        h=scope->api.open("false",0,0,SendOnly);
        if(h==INVALID_HANDLE_VALUE){fprintf(stderr,"WBD_DIVERT_TX_OPEN_FAILED error=%lu\n",(unsigned long)GetLastError());return false;}
        UINT64 major=0,minor=0;
        return scope->api.get(h,3,&major)&&scope->api.get(h,4,&minor)&&major==2&&minor==2;
    }
    // 1 = copied all; 0 = no syscall attempted; -1 = whole batch uncertain.
    int submit(const uint8_t* data,size_t len,const Address* addr,size_t count){
        UINT copied=0;++calls;
        BOOL ok=scope->api.send(h,data,UINT(len),&copied,0,addr,UINT(count*sizeof(Address)),nullptr);
        if(ok&&copied==len){copiedTotal+=count;copiedBytes+=len;return 1;}
        uncertain+=count;++uncertainCalls;
        DWORD error=ok?ERROR_WRITE_FAULT:GetLastError();
        scope->fail("send-uncertain-all",error);
        return -1;
    }
    Address address() const{
        // Our validated packets are TCP only and built with the applicable
        // IP/TCP checksums complete. The absent IPv6 IP and UDP checksums
        // also need their skip bits set: WinDivert 2.2 otherwise invokes its
        // packet parser/checksum helper even for an absent protocol.
        Address a{};a.flags=Outbound|IPChecksum|TCPChecksum|UDPChecksum|(scope->family==6?IPv6:0);
        a.network.ifindex=scope->index;return a;
    }
    int cold_write(const uint8_t* p,size_t n){
        if(scope->fatal||!p||!n||!valid_tx(*scope,p,n))return 0;
        auto a=address();return submit(p,n,&a,1);
    }
    bool prepare(const size_t* lengths,size_t count,uint8_t** frames){
        if(scope->fatal||!lengths||count>TxMax||!frames)return false;
        size_t used=0;
        for(size_t i=0;i<count;++i){
            size_t len=lengths[i];
            if(!len||len>Chunk||len>packed.size()-used)return false;
            frames[i]=packed.data()+used;used+=len;
        }
        return true;
    }
    template<bool Direct>
    int staged(const size_t* lengths,size_t count){
        if(scope->fatal||!lengths||count>TxMax)return 0;
        if(!count)return 1;
        size_t used=0;
        for(size_t i=0;i<count;++i){
            size_t len=lengths[i];
            if(!len||len>Chunk||len>packed.size()-used)return 0;
            const uint8_t* p=Direct?packed.data()+used:slots[i].data();
            if(!valid_tx(*scope,p,len))return 0;
            if constexpr(!Direct)memcpy(packed.data()+used,p,len);
            used+=len;addresses[i]=address();
        }
        return submit(packed.data(),used,addresses.data(),count);
    }
};
}
extern "C" int wbd_divert_open(uint32_t index,int family,const uint8_t* local,const uint8_t* peer,
    uint16_t peer_port,const uint16_t* ports,size_t count,const char* filter,void** handles){
    if(!index||(family!=4&&family!=6)||!local||!peer||!peer_port||!ports||!count||count>PortMax||!filter||!handles)return 0;
    handles[0]=handles[1]=nullptr;
    try{
        auto s=std::make_shared<Scope>();s->index=index;s->family=family;s->peerPort=peer_port;
        size_t alen=family==4?4:16;
        memcpy(s->local.data(),local,alen);memcpy(s->peer.data(),peer,alen);
        for(size_t i=0;i<count;++i){
            if(!ports[i]||s->has(ports[i]))return 0;
            s->ports[s->portCount++]=ports[i];
        }
        if(!s->route_matches()){
            fprintf(stderr,"WBD_DIVERT_OPEN_ROUTE_MISMATCH ifindex=%u family=%d\n",index,family);return 0;
        }
        if(!s->api.load()){fprintf(stderr,"WBD_DIVERT_DLL_OPEN_ERROR error=%lu\n",(unsigned long)GetLastError());return 0;}
        auto rx=std::make_unique<Rx>(s);auto tx=std::make_unique<Tx>(s);
        if(!tx->open()||!rx->open(filter))return 0;
        handles[0]=rx.release();handles[1]=tx.release();
        fprintf(stderr,"WBD_DIVERT_OPEN ifindex=%u family=%d lanes=%zu rx_handles=1\n",index,family,count);return 1;
    }catch(...){return 0;}
}
// The shared filter has immutable port membership. Existing callers must
// retire and reopen the whole generation (no in-place MBB on this carrier).
extern "C" int wbd_divert_rx_change_port(void*,uint16_t,int){return 0;}
extern "C" int wbd_divert_rx_borrow(void* raw,Frame* out,size_t max){
    auto* r=static_cast<Rx*>(raw);return r?r->borrow(out,max):-1;
}
extern "C" int wbd_divert_rx_release(void* raw){
    auto* r=static_cast<Rx*>(raw);return r&&r->release();
}
extern "C" int wbd_divert_rx_events(void* raw,uintptr_t* out,size_t cap){
    auto* r=static_cast<Rx*>(raw);return r?r->events(out,cap):-1;
}
extern "C" int wbd_divert_rx_cold_read(void* raw,uint8_t* dst,size_t cap){
    auto* r=static_cast<Rx*>(raw);if(!r||!dst)return -1;
    Frame f{};int n=r->borrow(&f,1);
    if(n==0){
        uintptr_t id{};
        if(r->events(&id,1)!=1)return -1;
        ++r->waits;DWORD result=WaitForSingleObject(reinterpret_cast<HANDLE>(id),50);
        if(result==WAIT_TIMEOUT)return 0;
        if(result!=WAIT_OBJECT_0)return -1;
        n=r->borrow(&f,1);
    }
    if(n<=0)return n;
    int len=f.len<=cap?int(f.len):-1;
    if(len>0)memcpy(dst,f.data,f.len);
    return r->release()?len:-1;
}
extern "C" int wbd_divert_tx_credit(void* raw,size_t wanted){
    auto* t=static_cast<Tx*>(raw);
    return !t||t->scope->fatal?-1:int(std::min(wanted,TxMax));
}
extern "C" int wbd_divert_tx_reserve(void* raw,size_t count,uint8_t** frames){
    auto* t=static_cast<Tx*>(raw);
    if(!t||t->scope->fatal||count>TxMax||!frames)return 0;
    for(size_t i=0;i<count;++i)frames[i]=t->slots[i].data();return 1;
}
extern "C" int wbd_divert_tx_submit(void* raw,const size_t* lengths,size_t count){
    auto* t=static_cast<Tx*>(raw);return t?t->staged<false>(lengths,count):0;
}
extern "C" int wbd_divert_tx_prepare(void* raw,const size_t* lengths,size_t count,uint8_t** frames){
    auto* t=static_cast<Tx*>(raw);return t&&t->prepare(lengths,count,frames);
}
extern "C" int wbd_divert_tx_submit_packed(void* raw,const size_t* lengths,size_t count){
    auto* t=static_cast<Tx*>(raw);return t?t->staged<true>(lengths,count):0;
}
extern "C" int wbd_divert_tx_send_one(void* raw,const uint8_t* bytes,size_t len){
    auto* t=static_cast<Tx*>(raw);return t?t->cold_write(bytes,len):0;
}
extern "C" int wbd_divert_tx_failed(void* raw){
    auto* t=static_cast<Tx*>(raw);return !t||t->scope->fatal;
}
extern "C" int wbd_divert_tx_cold_write(void* raw,const uint8_t* bytes,size_t len){
    auto* t=static_cast<Tx*>(raw);return t&&t->cold_write(bytes,len)==1;
}
extern "C" void wbd_divert_rx_close(void* raw){
    auto* r=static_cast<Rx*>(raw);if(!r)return;
    fprintf(stderr,"WBD_DIVERT_RX_STOP received=%llu batches=%llu borrowed=%llu released=%llu received_bytes=%llu waits=%llu\n",
        (unsigned long long)r->scope->rxReceived,(unsigned long long)r->scope->rxBatches,
        (unsigned long long)r->borrowedTotal,(unsigned long long)r->releasedTotal,
        (unsigned long long)r->scope->rxBytes,(unsigned long long)r->waits);
    delete r;
}
extern "C" void wbd_divert_tx_close(void* raw){
    auto* t=static_cast<Tx*>(raw);if(!t)return;
    fprintf(stderr,"WBD_DIVERT_TX_STOP copied=%llu copied_bytes=%llu calls=%llu uncertain=%llu uncertain_calls=%llu\n",
        (unsigned long long)t->copiedTotal,(unsigned long long)t->copiedBytes,
        (unsigned long long)t->calls,(unsigned long long)t->uncertain,(unsigned long long)t->uncertainCalls);
    delete t;
}
