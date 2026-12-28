#define WIN32_LEAN_AND_MEAN
#include <winsock2.h>
#include <windows.h>
#include <ws2tcpip.h>
#include "windivert.h"
#include <cstdio>
#include <cstdint>
#include <cstring>
#include <string>
static int fail(const char* why){std::fprintf(stderr,"H3310_DRIVER_PROBE_FAIL stage=%s win32=%lu wsa=%d\n",why,GetLastError(),WSAGetLastError());return 1;}
struct Socket { SOCKET v=INVALID_SOCKET; ~Socket(){if(v!=INVALID_SOCKET)closesocket(v);} };
struct Divert { HANDLE v=INVALID_HANDLE_VALUE; ~Divert(){if(v!=INVALID_HANDLE_VALUE){WinDivertShutdown(v,WINDIVERT_SHUTDOWN_BOTH);WinDivertClose(v);}} };
struct Event { HANDLE v=nullptr; ~Event(){if(v)CloseHandle(v);} };
static bool bind_owned(Socket& s,sockaddr_in& addr) {
    s.v=socket(AF_INET,SOCK_DGRAM,IPPROTO_UDP);
    if(s.v==INVALID_SOCKET)return false;
    BOOL exclusive=TRUE;
    if(setsockopt(s.v,SOL_SOCKET,SO_EXCLUSIVEADDRUSE,reinterpret_cast<char*>(&exclusive),sizeof(exclusive))==SOCKET_ERROR)return false;
    addr.sin_family=AF_INET; addr.sin_addr.s_addr=htonl(INADDR_LOOPBACK); addr.sin_port=0;
    int len=sizeof(addr);
    return bind(s.v,reinterpret_cast<sockaddr*>(&addr),sizeof(addr))==0&&getsockname(s.v,reinterpret_cast<sockaddr*>(&addr),&len)==0;
}
static int run(){
    Socket src,dst; sockaddr_in a{},b{};
    if(!bind_owned(src,a)||!bind_owned(dst,b))return fail("owned_socket_bind");
    DWORD timeout=5000;
    if(setsockopt(dst.v,SOL_SOCKET,SO_RCVTIMEO,reinterpret_cast<char*>(&timeout),sizeof(timeout))!=0)return fail("recv_timeout");
    unsigned sport=ntohs(a.sin_port),dport=ntohs(b.sin_port);
    char filter[512];
    std::snprintf(filter,sizeof(filter),"outbound and loopback and ip and udp and ip.SrcAddr == 127.0.0.1 and ip.DstAddr == 127.0.0.1 and udp.SrcPort == %u and udp.DstPort == %u",sport,dport);
    Divert div; div.v=WinDivertOpen(filter,WINDIVERT_LAYER_NETWORK,0,0);
    if(div.v==INVALID_HANDLE_VALUE)return fail("WinDivertOpen");
    std::printf("H3310_DRIVER_OPEN_OK layer=network filter=%s\n",filter);
    UINT64 verMajor=0,verMinor=0;
    if(!WinDivertGetParam(div.v,WINDIVERT_PARAM_VERSION_MAJOR,&verMajor)||!WinDivertGetParam(div.v,WINDIVERT_PARAM_VERSION_MINOR,&verMinor))return fail("driver_version");
    if(verMajor!=2||verMinor!=2)return fail("driver_wrong_version");
    std::printf("H3310_DRIVER_API_VERSION major=%llu minor=%llu\n",(unsigned long long)verMajor,(unsigned long long)verMinor);
    const unsigned char payload[]={0x57,0x42,0x44,0x33,0x33,0x31,0x30,0x00,0x91,0x53,0x2a,0xe7,0x7f,0x01};
    unsigned char pkt[2048]{}; WINDIVERT_ADDRESS addr{}; UINT n=0,addrLen=sizeof(addr);
    Event ev; ev.v=CreateEventW(nullptr,TRUE,FALSE,nullptr);if(!ev.v)return fail("event");
    OVERLAPPED ov{};ov.hEvent=ev.v;
    BOOL ready=WinDivertRecvEx(div.v,pkt,sizeof(pkt),&n,0,&addr,&addrLen,&ov);
    if(!ready&&GetLastError()!=ERROR_IO_PENDING)return fail("RecvEx");
    bool pending=!ready;
    int sent=sendto(src.v,reinterpret_cast<const char*>(payload),sizeof(payload),0,reinterpret_cast<const sockaddr*>(&b),sizeof(b));
    if(sent!=sizeof(payload)){
        if(pending){CancelIoEx(div.v,&ov);DWORD ignore=0;GetOverlappedResult(div.v,&ov,&ignore,TRUE);}
        return fail("udp_sendto");
    }
    if(pending){
        if(WaitForSingleObject(ev.v,5000)!=WAIT_OBJECT_0){
            CancelIoEx(div.v,&ov);DWORD ignore=0;GetOverlappedResult(div.v,&ov,&ignore,TRUE);return fail("receive_timeout");
        }
        DWORD got=0;if(!GetOverlappedResult(div.v,&ov,&got,FALSE))return fail("recv_result");n=got;
    }
    if(n<28||addrLen!=sizeof(addr)||!addr.Outbound||!addr.Loopback||addr.IPv6||!((pkt[0]>>4)==4))return fail("address_or_ip");
    size_t ihl=(pkt[0]&15)*4;
    if(ihl<20||n!=ihl+8+sizeof(payload)||pkt[9]!=IPPROTO_UDP||pkt[12]!=127||pkt[15]!=1||pkt[16]!=127||pkt[19]!=1)return fail("ip_or_len");
    unsigned sp=(unsigned(pkt[ihl])<<8)|pkt[ihl+1],dp=(unsigned(pkt[ihl+2])<<8)|pkt[ihl+3];
    if(sp!=sport||dp!=dport||std::memcmp(pkt+ihl+8,payload,sizeof(payload))!=0)return fail("tuple_payload");
    std::printf("H3310_DRIVER_RX_OK bytes=%u outbound=%u loopback=%u ifidx=%u\n",n,unsigned(addr.Outbound),unsigned(addr.Loopback),addr.Network.IfIdx);
    UINT inj=0;
    if(!WinDivertSend(div.v,pkt,n,&inj,&addr)||inj!=n)return fail("inject");
    unsigned char delivered[64]{};sockaddr_in peer{};int peerLen=sizeof(peer);
    int got=recvfrom(dst.v,reinterpret_cast<char*>(delivered),sizeof(delivered),0,reinterpret_cast<sockaddr*>(&peer),&peerLen);
    if(got!=sizeof(payload)||peer.sin_addr.s_addr!=a.sin_addr.s_addr||peer.sin_port!=a.sin_port||std::memcmp(delivered,payload,sizeof(payload)))return fail("real_udp_delivery");
    std::printf("H3310_DRIVER_TX_OK injected_bytes=%u delivered_payload=%d exact=1\n",inj,got);
    if(!WinDivertShutdown(div.v,WINDIVERT_SHUTDOWN_BOTH)||!WinDivertClose(div.v))return fail("shutdown_close");
    div.v=INVALID_HANDLE_VALUE;
    std::printf("H3310_DRIVER_LOOPBACK_PASS real_recv=1 real_send=1 exact_payload=1 stop=1 physical_nic=NOT_RUN\n");
    return 0;
}
int main(){WSADATA w{};if(WSAStartup(MAKEWORD(2,2),&w)!=0)return fail("WSAStartup");int r=run();WSACleanup();return r;}
