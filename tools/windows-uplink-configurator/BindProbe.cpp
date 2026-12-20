// WinXDP API 3, official SDK. Never installs a filter program, redirects or sends packets.
#define XDP_API_VERSION 3
#define XDP_INCLUDE_WINCOMMON
#include <xdpapi.h>
#include <afxdp_helper.h>
#include <cstdio>
#include <cstdlib>
#include <cerrno>
#include <limits>

int main(int argc,char **argv) {
    if(argc!=2 || !argv[1][0] || argv[1][0]<'0' || argv[1][0]>'9')return 2;
    char *end=nullptr; errno=0;
    const auto index=std::strtoul(argv[1],&end,10);
    if(errno||*end||!index||index>(std::numeric_limits<UINT32>::max)())return 2;
    constexpr UINT32 slots=64, chunk=2048;
    HANDLE socket=nullptr;
    auto *memory=VirtualAlloc(nullptr,slots*chunk,MEM_COMMIT|MEM_RESERVE,PAGE_READWRITE);
    if(!memory)return 3;
    const char *phase="XSK_CREATE";
    auto h=XskCreate(&socket);
    if(!XDP_FAILED(h)) {
        phase="XSK_UMEM";
        XSK_UMEM_REG reg{};
        reg.TotalSize=slots*chunk;reg.ChunkSize=chunk;reg.Address=memory;
        h=XskSetSockopt(socket,XSK_SOCKOPT_UMEM_REG,&reg,sizeof(reg));
    }
    if(!XDP_FAILED(h)){
        phase="XSK_GENERIC_RX_TX_BIND";
        h=XskBind(socket,static_cast<UINT32>(index),0,XSK_BIND_FLAG_RX|XSK_BIND_FLAG_TX|XSK_BIND_FLAG_GENERIC);
    }
    if(!XDP_FAILED(h)){
        phase="XSK_RINGS";
        const UINT32 options[]={ XSK_SOCKOPT_RX_RING_SIZE,XSK_SOCKOPT_RX_FILL_RING_SIZE,
            XSK_SOCKOPT_TX_RING_SIZE,XSK_SOCKOPT_TX_COMPLETION_RING_SIZE };
        for(const auto x:options){
            h=XskSetSockopt(socket,x,&slots,sizeof(slots));
            if(XDP_FAILED(h))break;
        }
    }
    if(!XDP_FAILED(h)){
        phase="XSK_ACTIVATE";
        h=XskActivate(socket,XSK_ACTIVATE_FLAG_NONE);
    }
    if(!XDP_FAILED(h)){
        phase="XSK_RINGS_READBACK";
        XSK_RING_INFO_SET info{};
        UINT32 size=sizeof(info);
        h=XskGetSockopt(socket,XSK_SOCKOPT_RING_INFO,&info,&size);
    }
    if(socket)CloseHandle(socket);
    VirtualFree(memory,0,MEM_RELEASE);
    if(XDP_FAILED(h)){std::fprintf(stderr,"%s 0x%08lx\n",phase,(unsigned long)h);return 1;}
    std::printf("GENERIC_BOUND_RX_TX IFINDEX=%lu QUEUE=0\n",(unsigned long)index);
    return 0;
}
