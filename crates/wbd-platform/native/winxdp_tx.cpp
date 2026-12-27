// One TX owner, no extra thread, official XDP SDK v3 header-only IOCTLs.
// No protocol/packet encoding here. Rust writes the registered chunks.
#define XDP_API_VERSION 3
#define XDP_INCLUDE_WINCOMMON
#define NOMINMAX
#include <xdpapi.h>
#ifdef WBD_XDP_NATIVE_TRIAL
#include <xdpapi_experimental.h>
#endif
#include <afxdp_helper.h>
#include <iphlpapi.h>
#include <ws2tcpip.h>
#include <cstdio>
#include <cstring>
#include <cstddef>
#include "winxdp_tx_stall.hpp"

namespace {
// Original NPF sends <=16 ready frames/64KiB. XDP is asynchronous:
// outage 31612-30590=1022 outstanding; one maximal Normal turn
// 32 fresh + 40 parity + 4 controls + 1 ACK = 77. Power-of-two
// ceil(1022+77)=2048, not a substitute for completion credit.
constexpr UINT32 Slots=2048, Chunk=4096, Batch=16;
// H3303 physical-ring experiment only. Resolve once before socket/UMEM
// creation. No source, FEC, credit or completion policy is changed.
UINT32 configured_product_tx_slots(UINT32 fallback){
    char raw[16]{};
    const DWORD n=GetEnvironmentVariableA("WBD_H3303_WIN_TX_RING_SLOTS",raw,sizeof(raw));
    if(!n||(n==1&&raw[0]=='0'))return fallback;
    if(n==2&&!std::strcmp(raw,"32"))return 32;
    if(n==2&&!std::strcmp(raw,"64"))return 64;
    if(n==4&&!std::strcmp(raw,"2048"))return Slots;
    std::fprintf(stderr,"WBD_H3303_XDP_TX_RING_INVALID supported=0,32,64,2048 length=%lu\n",(unsigned long)n);
    return 0;
}
#ifdef WBD_XDP_PRESSURE_LAB
// Test DLL only. Resolve cold knobs once, no getenv or clock on each frame.
UINT32 lab_value(const char* name,UINT32 fallback,UINT32 a,UINT32 b,UINT32 c){
    char raw[16]{};
    DWORD n=GetEnvironmentVariableA(name,raw,sizeof(raw));
    if(!n||n>=sizeof(raw))return fallback;
    UINT32 v=0;
    for(DWORD i=0;i<n;++i){if(raw[i]<'0'||raw[i]>'9')return fallback;v=v*10+UINT32(raw[i]-'0');}
    return v==a||v==b||v==c?v:fallback;
}
#endif
struct TxOwner {
    HANDLE socket,completion_event;
    XDP_OVERLAPPED completion_ov;
    bool completion_pending;
    unsigned char* umem;
    XSK_RING tx,completion;
    UINT64 free_chunks[Slots];
    UINT32 free_count,reserved_index,reserved_count;
    UINT64 published,completed,pokes,credit_limited,completion_waits;
    bool reported;
    WbdXdpTxStall stall;
#ifdef WBD_XDP_PRESSURE_LAB
    UINT32 slots,peak_pending,peak_unreclaimed;
    UINT64 samples,zero_credit,partial_credit,credit_calls;
    bool early_reclaim,publish_reclaim;
    UINT64 reclaim_calls,reclaim_batches,reclaim_pokes,early_reclaims;
#endif
};
bool reclaim(TxOwner* o,bool poke=true) {
    UINT32 index;
    UINT32 n=XskRingConsumerReserve(&o->completion,Slots,&index);
#ifdef WBD_XDP_PRESSURE_LAB
    ++o->reclaim_calls;if(n)++o->reclaim_batches;
#endif
    for(UINT32 i=0;i<n;++i)
        o->free_chunks[o->free_count++]=*static_cast<UINT64*>(XskRingGetElement(&o->completion,index+i));
    if(n){
        XskRingConsumerRelease(&o->completion,n);o->completed+=n;
        // The SDK explicitly requires a poke on completion consumption
        // when NEED_POKE is set, even if no new frame will be published.
        if(poke&&XskRingProducerNeedPoke(&o->tx)){
#ifdef WBD_XDP_PRESSURE_LAB
            ++o->reclaim_pokes;
#endif
            XSK_NOTIFY_RESULT_FLAGS result{};++o->pokes;
            HRESULT hr=XskNotifySocket(o->socket,XSK_NOTIFY_FLAG_POKE_TX,0,&result);
            if(FAILED(hr)){std::fprintf(stderr,"WBD_XDP_TX_COMPLETION_POKE_FAILED hr=0x%08lx\n",(unsigned long)hr);return false;}
        }
    }
    return true;
}
// A pending WAIT_TX carries no ownership and is NOT evidence of progress.
// If completion credit remains truly zero, periodically observe the
// existing SDK NEED_POKE flag, even while the SAME notification is pending.
// Never cancel/re-arm it here and never turn a peek into new credit.
bool service_zero_credit(TxOwner* o){
    if(o->free_count){
        if(o->stall.active)o->stall.recovered(GetTickCount64());
        return true;
    }
    const UINT64 now=GetTickCount64();
    const auto decision=o->stall.blocked(now,o->published,o->completed);
    const bool need=(decision.check||decision.log)&&XskRingProducerNeedPoke(&o->tx);
    if(decision.log){
        const UINT32 tx_pending=ReadUInt32Acquire(o->tx.SharedProducer)-ReadUInt32Acquire(o->tx.SharedConsumer);
        const UINT32 completion_ready=ReadUInt32Acquire(o->completion.SharedProducer)-ReadUInt32Acquire(o->completion.SharedConsumer);
        const DWORD event_state=o->completion_event?WaitForSingleObject(o->completion_event,0):MAXDWORD;
        std::fprintf(stderr,"H3285_XDP_TX_STALL elapsed_ms=%llu free=%u published=%llu completed=%llu tx_pending=%u completion_ready=%u need_poke=%u async_pending=%u event_state=%lu checks=%llu repokes=%llu\n",
            now-o->stall.since_ms,o->free_count,o->published,o->completed,tx_pending,completion_ready,
            need?1u:0u,o->completion_pending?1u:0u,(unsigned long)event_state,o->stall.checks,o->stall.repokes);
    }
    // Check at <=10Hz only during real zero-credit/no-progress. The
    // original publish/reclaim/initial async poke remain primary.
    if(decision.check&&need&&o->published>o->completed){
        XSK_NOTIFY_RESULT_FLAGS result{};++o->pokes;++o->stall.repokes;
        HRESULT hr=XskNotifySocket(o->socket,XSK_NOTIFY_FLAG_POKE_TX,0,&result);
        if(FAILED(hr)){
            std::fprintf(stderr,"H3285_XDP_TX_STALL_POKE_FAILED hr=0x%08lx\n",(unsigned long)hr);
            return false;
        }
    }
    return true;
}
void close_owner(TxOwner* o){
    if(o->completion_pending){
        CancelIoEx(o->socket,&o->completion_ov);
        WaitForSingleObject(o->completion_event,INFINITE);
    }
    if(o->socket)CloseHandle(o->socket);
    if(o->completion_event)CloseHandle(o->completion_event);
    if(o->umem)VirtualFree(o->umem,0,MEM_RELEASE);
    HeapFree(GetProcessHeap(),0,o);
}
// Resolve the original physical flow identity, not the Wintun ifindex.
DWORD physical_index(const unsigned char* ip,const unsigned char* mac){
    ULONG size=0;
    if(GetIpAddrTable(nullptr,&size,FALSE)!=ERROR_INSUFFICIENT_BUFFER)return 0;
    auto* table=static_cast<MIB_IPADDRTABLE*>(HeapAlloc(GetProcessHeap(),0,size));
    if(!table)return 0;
    DWORD result=0,address;
    std::memcpy(&address,ip,4);
    if(GetIpAddrTable(table,&size,FALSE)==NO_ERROR){
        for(DWORD i=0;i<table->dwNumEntries;++i){
            if(table->table[i].dwAddr!=address)continue;
            MIB_IFROW row{};row.dwIndex=table->table[i].dwIndex;
            if(GetIfEntry(&row)==NO_ERROR&&row.dwPhysAddrLen==6&&!std::memcmp(row.bPhysAddr,mac,6)){
                result=row.dwIndex;break;
            }
        }
    }
    HeapFree(GetProcessHeap(),0,table);
    return result;
}
}
static TxOwner* open_tx(DWORD ifindex,UINT32 slots,XSK_BIND_FLAGS mode,HRESULT* result){
    auto* o=static_cast<TxOwner*>(HeapAlloc(GetProcessHeap(),HEAP_ZERO_MEMORY,sizeof(TxOwner)));
    if(!o){*result=E_OUTOFMEMORY;return nullptr;}
    HRESULT status=E_OUTOFMEMORY;
    XSK_UMEM_REG reg{};
    XSK_RING_INFO_SET info{};
    UINT32 size=sizeof(info);
    o->umem=static_cast<unsigned char*>(VirtualAlloc(nullptr,slots*Chunk,MEM_RESERVE|MEM_COMMIT,PAGE_READWRITE));
    if(!o->umem)goto fail;
    status=XskCreate(&o->socket);if(FAILED(status))goto fail;
    reg.TotalSize=slots*Chunk;reg.ChunkSize=Chunk;reg.Address=o->umem;
    status=XskSetSockopt(o->socket,XSK_SOCKOPT_UMEM_REG,&reg,sizeof(reg));if(FAILED(status))goto fail;
    // Generic is the explicit first comparison on WSL vEthernet.
    status=XskBind(o->socket,ifindex,0,XSK_BIND_FLAG_TX|mode);if(FAILED(status))goto fail;
    status=XskSetSockopt(o->socket,XSK_SOCKOPT_TX_RING_SIZE,&slots,sizeof(slots));if(FAILED(status))goto fail;
    status=XskSetSockopt(o->socket,XSK_SOCKOPT_TX_COMPLETION_RING_SIZE,&slots,sizeof(slots));if(FAILED(status))goto fail;
    status=XskActivate(o->socket,XSK_ACTIVATE_FLAG_NONE);if(FAILED(status))goto fail;
    status=XskGetSockopt(o->socket,XSK_SOCKOPT_RING_INFO,&info,&size);if(FAILED(status))goto fail;
    XskRingInitialize(&o->tx,&info.Tx);XskRingInitialize(&o->completion,&info.Completion);
    // The small-ring arm must prove the actual SDK ring sizes; never run
    // a nominal32 comparison against an obscured or rounded larger ring.
    if(slots==32||slots==64){
        if(o->tx.Size!=slots||o->completion.Size!=slots){
            std::fprintf(stderr,"WBD_H3303_XDP_TX_RING_READBACK_MISMATCH requested=%u tx_size=%u completion_size=%u\n",
                slots,o->tx.Size,o->completion.Size);
            status=E_FAIL;goto fail;
        }
        std::fprintf(stderr,"WBD_H3303_XDP_TX_RING_READY requested=%u tx_size=%u completion_size=%u umem_frames=%u umem_bytes=%llu\n",
            slots,o->tx.Size,o->completion.Size,slots,UINT64(slots)*Chunk);
    }
    for(UINT32 i=0;i<slots;++i)o->free_chunks[i]=UINT64(i)*Chunk;
    o->free_count=slots;
#ifdef WBD_XDP_PRESSURE_LAB
    o->slots=slots;
    {char policy[32]{};GetEnvironmentVariableA("WBD_XDP_LAB_POLICY",policy,sizeof(policy));
    o->early_reclaim=slots==Slots&&!std::strcmp(policy,"rx-single-reclaim");
    char publish[4]{};
    o->publish_reclaim=o->early_reclaim&&GetEnvironmentVariableA("WBD_XDP_PUBLISH_RECLAIM",publish,sizeof(publish))==1&&publish[0]=='1';}
#endif
    *result=S_OK;return o;
fail:
    *result=status;close_owner(o);return nullptr;
}
extern "C" void* wbd_xdp_tx_open_index(DWORD ifindex){
    const UINT32 slots=configured_product_tx_slots(Slots);
    if(!slots)return nullptr;
    HRESULT status;
    auto* o=open_tx(ifindex,slots,XSK_BIND_FLAG_GENERIC,&status);
    if(o)std::fprintf(stderr,"WBD_XDP_TX_READY ifindex=%lu queue=0 slots=%u chunk=%u provider=generic\n",ifindex,slots,Chunk);
    else std::fprintf(stderr,"WBD_XDP_TX_OPEN_FAILED ifindex=%lu hr=0x%08lx\n",ifindex,(unsigned long)status);
    return o;
}
extern "C" void* wbd_xdp_tx_open(const unsigned char* ip,const unsigned char* mac){
    DWORD ifindex=physical_index(ip,mac);
    if(!ifindex){std::fprintf(stderr,"WBD_XDP_TX no physical IP/MAC match\n");return nullptr;}
    return wbd_xdp_tx_open_index(ifindex);
}
// A single producer owns every free chunk. Completion can only ADD
// credit; publication is the sole operation consuming it. No lock,
// queue, wait or IOCTL in the sufficient-credit case.
extern "C" int wbd_xdp_tx_credit(void* raw,UINT32 wanted){
    auto* o=static_cast<TxOwner*>(raw);
    if(o->free_count<wanted&&!reclaim(o))return -1;
#ifdef WBD_XDP_PRESSURE_LAB
    // Refill ahead of exhaustion only if a real large completion batch
    // is already available. No wait, no deferral of the required poke.
    else if(o->early_reclaim&&!o->publish_reclaim&&o->free_count>=wanted&&o->free_count<=512&&
        ReadUInt32Acquire(o->completion.SharedProducer)-*o->completion.SharedConsumer>=512){
        ++o->early_reclaims;if(!reclaim(o))return -1;
    }
#endif
    if(o->free_count<wanted){
        ++o->credit_limited;
        if(XskRingError(&o->tx)||XskRingError(&o->completion))return -1;
    }
    if((!o->free_count||o->stall.active)&&!service_zero_credit(o))return -1;
#ifdef WBD_XDP_PRESSURE_LAB
    if(!o->free_count)++o->zero_credit;
    else if(o->free_count<wanted)++o->partial_credit;
    if((++o->credit_calls&255)==0){
        ++o->samples;
        UINT32 ready=ReadUInt32Acquire(o->completion.SharedProducer)-*o->completion.SharedConsumer;
        UINT32 outstanding=o->slots-o->free_count;
        UINT32 pending=outstanding>ready?outstanding-ready:0;
        if(pending>o->peak_pending)o->peak_pending=pending;
        if(outstanding>o->peak_unreclaimed)o->peak_unreclaimed=outstanding;
    }
#endif
    return static_cast<int>(o->free_count<wanted?o->free_count:wanted);
}
// WAIT_TX signals available completion descriptors, not remote ACK.
// Only a credit-starved worker arms this event; the original Stop/
// Direct/owner events still share its WAIT_ANY set.
extern "C" uintptr_t wbd_xdp_tx_completion_event(void* raw){
    auto* o=static_cast<TxOwner*>(raw);
    if(!o->completion_event){
        o->completion_event=CreateEventW(nullptr,TRUE,FALSE,nullptr);
        if(!o->completion_event)return 0;
    }
    if(o->completion_pending){
        DWORD state=WaitForSingleObject(o->completion_event,0);
        if(state==WAIT_TIMEOUT){
            // Do not replace a live OVERLAPPED. An existing unsignaled
            // wait cannot suppress a newly asserted, bounded NEED_POKE.
            if(XskRingError(&o->tx)||XskRingError(&o->completion)||
               !service_zero_credit(o))return 0;
            return reinterpret_cast<uintptr_t>(o->completion_event);
        }
        if(state!=WAIT_OBJECT_0)return 0;
        XSK_NOTIFY_RESULT_FLAGS result{};
        HRESULT hr=XskGetNotifyAsyncResult(&o->completion_ov,&result);
        o->completion_pending=false;
        if(FAILED(hr))return 0;
    }
    if(XskRingError(&o->tx)||XskRingError(&o->completion))return 0;
    ResetEvent(o->completion_event);
    o->completion_ov={};o->completion_ov.hEvent=o->completion_event;
    XSK_NOTIFY_FLAGS flags=XSK_NOTIFY_FLAG_WAIT_TX;
    // Official SDK requires a poke after reclaim as well as publish
    // whenever TX is marked NEED_POKE.
    if(XskRingProducerNeedPoke(&o->tx)){
        flags=static_cast<XSK_NOTIFY_FLAGS>(flags|XSK_NOTIFY_FLAG_POKE_TX);
        ++o->pokes;
    }
    ++o->completion_waits;
    HRESULT hr=XskNotifyAsync(o->socket,flags,&o->completion_ov);
    if(hr==HRESULT_FROM_WIN32(ERROR_IO_PENDING)){o->completion_pending=true;}
    else if(FAILED(hr)){std::fprintf(stderr,"WBD_XDP_TX_COMPLETION_NOTIFY_FAILED hr=0x%08lx\n",(unsigned long)hr);return 0;}
    else SetEvent(o->completion_event);
    return reinterpret_cast<uintptr_t>(o->completion_event);
}
extern "C" int wbd_xdp_tx_reserve(void* raw,size_t count,unsigned char** frames){
    auto* o=static_cast<TxOwner*>(raw);
    if(o->free_count<count&&!reclaim(o))return 0;
    if(count>Batch||count>o->free_count||
       XskRingProducerReserve(&o->tx,static_cast<UINT32>(count),&o->reserved_index)!=count){
        std::fprintf(stderr,"WBD_XDP_TX_RING_FULL requested=%zu free=%u published=%llu completed=%llu\n",count,o->free_count,o->published,o->completed);
        return 0;
    }
    o->reserved_count=static_cast<UINT32>(count);
    for(UINT32 i=0;i<count;++i)frames[i]=o->umem+o->free_chunks[o->free_count-1-i];
    return 1;
}
// Once published, chunks are driver-owned until completion. Poke failure is
// reported separately from the published prefix; never return them as unsent.
extern "C" int wbd_xdp_tx_publish(void* raw,const size_t* lengths,size_t count){
    auto* o=static_cast<TxOwner*>(raw);
    if(count>o->reserved_count)return 0;
    UINT32 n=static_cast<UINT32>(count);
    for(UINT32 i=0;i<n;++i){
        auto* d=static_cast<XSK_BUFFER_DESCRIPTOR*>(XskRingGetElement(&o->tx,o->reserved_index+i));
        d->Address.AddressAndOffset=o->free_chunks[--o->free_count];
        d->Length=static_cast<UINT32>(lengths[i]);d->Reserved=0;
    }
    XskRingProducerSubmit(&o->tx,n);o->published+=n;o->reserved_count=0;
#ifdef WBD_XDP_PRESSURE_LAB
    // The publication is the sole point that consumes free chunks.
    // At this boundary there are no outstanding unpublished chunk loans.
    // Return only completed addresses, then service the required TX poke
    // immediately for both ring advances. No timer, wait or FEC knowledge.
    const bool refill=o->publish_reclaim&&o->free_count<=512&&
        ReadUInt32Acquire(o->completion.SharedProducer)-*o->completion.SharedConsumer>=512;
    if(refill){
        ++o->early_reclaims;
        reclaim(o,false);
    }
#endif
    if(XskRingProducerNeedPoke(&o->tx)){
#ifdef WBD_XDP_PRESSURE_LAB
        if(refill)++o->reclaim_pokes;
#endif
        XSK_NOTIFY_RESULT_FLAGS result{};++o->pokes;
        HRESULT hr=XskNotifySocket(o->socket,XSK_NOTIFY_FLAG_POKE_TX,0,&result);
        if(FAILED(hr)){std::fprintf(stderr,"WBD_XDP_TX_POKE_FAILED hr=0x%08lx\n",(unsigned long)hr);return 0;}
    }
    return 1;
}
extern "C" void wbd_xdp_tx_report(void* raw){
    auto* o=static_cast<TxOwner*>(raw);
    if(o->reported)return;
    o->reported=true;
    reclaim(o,false);
    if(o->stall.active)o->stall.recovered(GetTickCount64());
    std::fprintf(stderr,"H3285_XDP_TX_STALL_STOP episodes=%llu checks=%llu repokes=%llu max_zero_credit_ms=%llu\n",
        o->stall.episodes,o->stall.checks,o->stall.repokes,o->stall.longest_ms);
#ifdef WBD_XDP_PRESSURE_LAB
    std::fprintf(stderr,"WBD_XDP_TX_RECLAIM_LAB enabled=%u calls=%llu batches=%llu early=%llu reclaim_pokes=%llu publish_mode=%u\n",o->early_reclaim?1u:0u,o->reclaim_calls,o->reclaim_batches,o->early_reclaims,o->reclaim_pokes,o->publish_reclaim?1u:0u);
    std::fprintf(stderr,"WBD_XDP_TX_LAB slots=%u samples=%llu peak_pending_sampled=%u peak_unreclaimed_sampled=%u credit_calls=%llu zero_credit=%llu partial_credit=%llu\n",o->slots,o->samples,o->peak_pending,o->peak_unreclaimed,o->credit_calls,o->zero_credit,o->partial_credit);
#endif
    if(o->tx.Size==32||o->tx.Size==64){
        std::fprintf(stderr,"WBD_H3303_XDP_TX_RING_STOP tx_size=%u completion_size=%u free_frames=%u published=%llu completed_before_close=%llu\n",
            o->tx.Size,o->completion.Size,o->free_count,o->published,o->completed);
    }
    XSK_STATISTICS stats{};UINT32 size=sizeof(stats);
    HRESULT hr=XskGetSockopt(o->socket,XSK_SOCKOPT_STATISTICS,&stats,&size);
    std::fprintf(stderr,"WBD_XDP_TX_STOP published=%llu completed_before_close=%llu pokes=%llu invalid=%llu stats_hr=0x%08lx credit_limited=%llu completion_waits=%llu\n",o->published,o->completed,o->pokes,stats.TxInvalidDescriptors,(unsigned long)hr,o->credit_limited,o->completion_waits);
}
extern "C" void wbd_xdp_tx_close(void* raw){
    wbd_xdp_tx_report(raw);
    // Socket close relinquishes all kernel references before UMEM is freed.
    close_owner(static_cast<TxOwner*>(raw));
}

#ifdef WBD_XDP_NATIVE_TRIAL
// One interface RX owner, original cold/steady handoff, no extra worker.
// Queue-local registered slices of one preallocated region keep each
// producer/consumer ownership independent without copying frames.
namespace {
// Per RSS queue, NOT divided across queues: one flow can hash to any
// one queue. Old NPF RX capture budget=16MiB per lane. NPF v1.88
// NPF_CAP_SIZE = sizeof(bpf_hdr) + caplen (20+14+1160=1194).
// floor(16MiB/1194)=14051 full-size frames; next power of two 16384.
// 2048-byte chunks retain the existing maximum IPv4+Ethernet coverage.
// This matches bulk/full-size capacity, not NPF's packed ACK-only capacity.
constexpr UINT32 RxSlots=16384,DnsSlots=16,MaxRxQueues=62,MaxPorts=4,MaxLivePorts=8,RxChunk=2048;
struct RxQueue {
    HANDLE socket,event;
    bool pending;
    XDP_OVERLAPPED ov;
    unsigned char* umem;
    XSK_RING rx,fill;
    UINT64 received,batches,waits,received_bytes;
#ifdef WBD_XDP_PRESSURE_LAB
    UINT64 samples,max_hold_ticks;
    UINT32 peak_ready;
    LARGE_INTEGER held_at;
    bool sampled;
    bool pending_fast,wake_reuse;
    UINT64 pending_skips,event_checks,wake_reused;
    UINT32 posted,peak_posted,low_batches;
    UINT64 expanded_samples,returned_chunks,borrowed_chunks;
#endif
};
struct RxOwner {
    HANDLE program,map;
    SOCKET ports[MaxLivePorts];
    UINT16 port_numbers[MaxLivePorts];
    // Optional cold-only mutable bitmap, pinned by the XDP program. No
    // additional ring, worker, or per-frame application lookup.
    LONG* port_set;
    UINT32 port_count;
    bool wsa;
    RxQueue* queues;
    unsigned char* umem;
    UINT32 count,next,batch_queue,batch_index,batch_count;
    bool single;
    HANDLE rss_scope;
#ifdef WBD_XDP_PRESSURE_LAB
    UINT32 quantum,slots;
    bool pooled,recycle;
    UINT32 pool_next,pool_total,pool_base,free_count;
    UINT32* free_slots;
#endif
};
#ifdef WBD_XDP_PRESSURE_LAB
constexpr UINT32 PoolBase=512,PoolWarm=8192,RecycleBase=2048;
#endif
struct RxFrame { const unsigned char* data; size_t len; };
void close_rx(RxOwner* o){
    if(o->program)CloseHandle(o->program);
    if(o->port_set)VirtualFree(o->port_set,0,MEM_RELEASE);
    if(o->map)CloseHandle(o->map);
    if(o->queues){
        for(UINT32 i=0;i<o->count;++i){
            auto* q=&o->queues[i];
            if(q->pending){
                CancelIoEx(q->socket,&q->ov);
                WaitForSingleObject(q->event,INFINITE);
            }
            if(q->socket)CloseHandle(q->socket);
            if(q->event)CloseHandle(q->event);
        }
        HeapFree(GetProcessHeap(),0,o->queues);
    }
    if(o->umem)VirtualFree(o->umem,0,MEM_RELEASE);
#ifdef WBD_XDP_PRESSURE_LAB
    if(o->free_slots)HeapFree(GetProcessHeap(),0,o->free_slots);
#endif
    // One scoped mapping per steady carrier, released after all RX sockets.
    // The driver restores the previous lower-edge table on handle close.
    if(o->rss_scope)CloseHandle(o->rss_scope);
    for(UINT32 i=0;i<MaxLivePorts;++i)if(o->ports[i]!=INVALID_SOCKET)closesocket(o->ports[i]);
    if(o->wsa)WSACleanup();
    HeapFree(GetProcessHeap(),0,o);
}
HRESULT rx_poke(RxQueue* q){
    XSK_NOTIFY_RESULT_FLAGS flags{};
    return XskNotifySocket(q->socket,XSK_NOTIFY_FLAG_POKE_RX,0,&flags);
}
HRESULT open_queue(RxQueue* q,DWORD index,UINT32 queue,UINT32 slots,XSK_BIND_FLAGS mode,UINT32 first,UINT32 initial,UINT32 total){
    HRESULT hr;
    XSK_UMEM_REG reg{};
    XSK_RING_INFO_SET info{};
    UINT32 size=sizeof(info),fi;
    q->event=CreateEventW(nullptr,TRUE,FALSE,nullptr);
    if(!q->event)return HRESULT_FROM_WIN32(GetLastError());
    q->ov.hEvent=q->event;
    hr=XskCreate(&q->socket);if(FAILED(hr))return hr;
    reg.TotalSize=UINT64(total)*RxChunk;reg.ChunkSize=RxChunk;reg.Address=q->umem;
    hr=XskSetSockopt(q->socket,XSK_SOCKOPT_UMEM_REG,&reg,sizeof(reg));if(FAILED(hr))return hr;
    hr=XskBind(q->socket,index,queue,XSK_BIND_FLAG_RX|mode);if(FAILED(hr))return hr;
    hr=XskSetSockopt(q->socket,XSK_SOCKOPT_RX_RING_SIZE,&slots,sizeof(slots));if(FAILED(hr))return hr;
    hr=XskSetSockopt(q->socket,XSK_SOCKOPT_RX_FILL_RING_SIZE,&slots,sizeof(slots));if(FAILED(hr))return hr;
    hr=XskActivate(q->socket,XSK_ACTIVATE_FLAG_NONE);if(FAILED(hr))return hr;
    hr=XskGetSockopt(q->socket,XSK_SOCKOPT_RING_INFO,&info,&size);if(FAILED(hr))return hr;
    XskRingInitialize(&q->rx,&info.Rx);XskRingInitialize(&q->fill,&info.Fill);
    if(XskRingProducerReserve(&q->fill,initial,&fi)!=initial)return E_FAIL;
    for(UINT32 i=0;i<initial;++i)*static_cast<UINT64*>(XskRingGetElement(&q->fill,fi+i))=UINT64(first+i)*RxChunk;
    XskRingProducerSubmit(&q->fill,initial);
#ifdef WBD_XDP_PRESSURE_LAB
    q->posted=q->peak_posted=initial;
#endif
    return rx_poke(q);
}
HRESULT arm_queue(RxQueue* q,bool already_signaled=false){
    XSK_NOTIFY_RESULT_FLAGS flags{};
    if(q->pending){
#ifdef WBD_XDP_PRESSURE_LAB
        // Negative fast path only. Actual event still owns result/rearm.
        if(q->pending_fast&&!HasOverlappedIoCompleted(&q->ov)){
            ++q->pending_skips;return S_OK;
        }
        // Rust's WAIT_ANY already observed this same manual-reset event.
        // Only its sole owner can reset/rearm it. Consume that result once.
        if(q->wake_reuse&&already_signaled){++q->wake_reused;}
        else{
            ++q->event_checks;
            if(WaitForSingleObject(q->event,0)!=WAIT_OBJECT_0)return S_OK;
        }
#else
        (void)already_signaled;
        if(WaitForSingleObject(q->event,0)!=WAIT_OBJECT_0)return S_OK;
#endif
        HRESULT hr=XskGetNotifyAsyncResult(&q->ov,&flags);
        q->pending=false;
        if(FAILED(hr))return hr;
    }
    ResetEvent(q->event);
    q->ov={};q->ov.hEvent=q->event;
    ++q->waits;
    HRESULT hr=XskNotifyAsync(q->socket,XSK_NOTIFY_FLAG_WAIT_RX,&q->ov);
    if(hr==HRESULT_FROM_WIN32(ERROR_IO_PENDING)){q->pending=true;return S_OK;}
    if(FAILED(hr))return hr;
    SetEvent(q->event);return S_OK;
}
}
// Port changes are serialized by the existing cold owner; only the driver
// reads these bits concurrently. Network-order index matches v1.4.0
// programinspect.c. Interlocked operations publish a whole aligned word.
static void change_port_bit(RxOwner* o,UINT16 port,bool add){
    const UINT16 bit=htons(port);
    const LONG mask=static_cast<LONG>(1UL<<(bit%32));
    if(add)InterlockedOr(o->port_set+bit/32,mask);
    else InterlockedAnd(o->port_set+bit/32,~mask);
}
static SOCKET reserve_port(UINT16 port,BOOL udp){
    const BOOL exclusive=TRUE;
    const DWORD dual=0;
    sockaddr_in6 address{};address.sin6_family=AF_INET6;address.sin6_port=htons(port);
    SOCKET p=socket(AF_INET6,udp?SOCK_DGRAM:SOCK_STREAM,udp?IPPROTO_UDP:IPPROTO_TCP);
    if(p==INVALID_SOCKET)return p;
    if(setsockopt(p,IPPROTO_IPV6,IPV6_V6ONLY,reinterpret_cast<const char*>(&dual),sizeof(dual))||
       setsockopt(p,SOL_SOCKET,SO_EXCLUSIVEADDRUSE,reinterpret_cast<const char*>(&exclusive),sizeof(exclusive))||
       bind(p,reinterpret_cast<sockaddr*>(&address),sizeof(address))){
        std::fprintf(stderr,"WBD_XDP_PORT_BIND_FAILED port=%u wsa=%d\n",port,WSAGetLastError());
        closesocket(p);return INVALID_SOCKET;
    }
    return p;
}
static RxOwner* open_rx(DWORD index,const UINT16* ports,UINT32 port_count,BOOL udp,XSK_BIND_FLAGS mode,HRESULT* result,const UINT8* rotate_ip,bool ipv6){
    auto* o=static_cast<RxOwner*>(HeapAlloc(GetProcessHeap(),HEAP_ZERO_MEMORY,sizeof(RxOwner)));
    if(!o){*result=E_OUTOFMEMORY;return nullptr;}
    o->port_count=port_count;
    for(UINT32 i=0;i<MaxLivePorts;++i)o->ports[i]=INVALID_SOCKET;
    UINT32 slots=udp?DnsSlots:RxSlots;
    // All steady TCP-shaped carriers share one actual RSS queue, including
    // the 2/4 Game ports. Cold DNS is a separate short-lived UDP carrier.
    bool single=!udp;
    bool inspect_mapping=single;
#ifdef WBD_XDP_PRESSURE_LAB
    if(!udp)slots=lab_value("WBD_XDP_LAB_RX",RxSlots,4096,8192,16384);
    o->slots=slots;
    o->quantum=udp?1:lab_value("WBD_XDP_LAB_QUANTUM",32,16,32,32);
    char policy[32]{};
    GetEnvironmentVariableA("WBD_XDP_LAB_POLICY",policy,sizeof(policy));
    const bool pending_fast=!udp&&port_count==1&&!std::strcmp(policy,"rx-pending");
    const bool single_policy=!std::strcmp(policy,"rx-single")||
        !std::strcmp(policy,"rx-single-reclaim")||!std::strcmp(policy,"rx-single-wake")||
        !std::strcmp(policy,"rx-single-cipher");
    // Explicit historical lab policies retain their old A/B meaning.
    // With no policy, the production default is exercised even in a lab DLL.
    if(policy[0])single=!udp&&single_policy;
    inspect_mapping=single||(!udp&&GetEnvironmentVariableA("WBD_XDP_SINGLE_RSS",nullptr,0)>0);
#endif
    HRESULT hr=E_FAIL;
    WSADATA wd{};
    HANDLE adapter=nullptr;
    XDP_RSS_CAPABILITIES caps{};UINT32 capSize=sizeof(caps);
    XDP_HOOK_ID hook{XDP_HOOK_L2,XDP_HOOK_RX,XDP_HOOK_INSPECT};
    XDP_RULE rules[MaxPorts]{};
    XDP_CREATE_PROGRAM_FLAGS flags=mode==XSK_BIND_FLAG_NATIVE?XDP_CREATE_PROGRAM_FLAG_NATIVE:XDP_CREATE_PROGRAM_FLAG_GENERIC;
    // TCP_DST matches IPv4 and IPv6. One non-listening reservation owns
    // the port for the original cold generation on both families.
    if(WSAStartup(MAKEWORD(2,2),&wd))goto fail;
    o->wsa=true;
    if(rotate_ip){
        o->port_set=static_cast<LONG*>(VirtualAlloc(nullptr,XDP_PORT_SET_BUFFER_SIZE,
            MEM_RESERVE|MEM_COMMIT,PAGE_READWRITE));
        if(!o->port_set){hr=E_OUTOFMEMORY;goto fail;}
    }
    for(UINT32 i=0;i<port_count;++i){
        o->ports[i]=reserve_port(ports[i],udp);
        if(o->ports[i]==INVALID_SOCKET)goto fail;
        o->port_numbers[i]=ports[i];
        if(o->port_set)change_port_bit(o,ports[i],true);
    }
    // This is the same RSS capability source used by ALL_QUEUES in the
    // official driver. Socket bind success alone is NOT queue inventory.
    hr=XdpInterfaceOpen(index,&adapter);if(FAILED(hr))goto fail;
    hr=XdpRssGetCapabilities(adapter,&caps,&capSize);
    if(FAILED(hr)){CloseHandle(adapter);adapter=nullptr;goto fail;}
    o->count=caps.NumberOfReceiveQueues?caps.NumberOfReceiveQueues:1;
    // Official v1.4 RSS disable is not implemented. Retain hash/key
    // and table length, map all entries to one existing processor.
    // Generic assigns the single processor to queue0. Native physical
    // NIC qualification is separate; do not silently omit RSS queues
    // without the actual table change and readback.
    if(inspect_mapping){
        alignas(XDP_RSS_CONFIGURATION) unsigned char buf[4096]{};
        auto* cfg=reinterpret_cast<XDP_RSS_CONFIGURATION*>(buf);
        UINT32 bytes=sizeof(buf);
        hr=XdpRssGet(adapter,cfg,&bytes);
        std::fprintf(stderr,"WBD_XDP_RSS_GET_BEFORE hr=0x%08lx bytes=%u hash=%u table_bytes=%u\n",
            (unsigned long)hr,bytes,cfg->HashType,unsigned(cfg->IndirectionTableSize));
        if(SUCCEEDED(hr)){
            if(cfg->IndirectionTableSize<sizeof(PROCESSOR_NUMBER)||
               cfg->IndirectionTableSize%sizeof(PROCESSOR_NUMBER)||
               UINT32(cfg->IndirectionTableOffset)+cfg->IndirectionTableSize>bytes)
                hr=E_INVALIDARG;
        }
        if(FAILED(hr)){CloseHandle(adapter);adapter=nullptr;goto fail;}
        auto* table=buf+cfg->IndirectionTableOffset;
        const UINT32 entries=cfg->IndirectionTableSize/sizeof(PROCESSOR_NUMBER);
        PROCESSOR_NUMBER selected{};
        std::memcpy(&selected,table,sizeof(selected));
        UINT32 distinct=0;
        for(UINT32 i=0;i<entries;++i){
            PROCESSOR_NUMBER a{};std::memcpy(&a,table+i*sizeof(a),sizeof(a));
            bool first=true;
            for(UINT32 j=0;j<i;++j){
                PROCESSOR_NUMBER b{};std::memcpy(&b,table+j*sizeof(b),sizeof(b));
                if(a.Group==b.Group&&a.Number==b.Number){first=false;break;}
            }
            if(first)++distinct;
        }
        std::fprintf(stderr,"WBD_XDP_RSS_MAP_BEFORE single=%u processors=%u entries=%u group=%u processor=%u\n",
            single?1u:0u,distinct,entries,unsigned(selected.Group),unsigned(selected.Number));
        if(single){
            // The XDP 1.4 official rssconfig sample uses exactly this flag.
            cfg->Flags=XDP_RSS_FLAG_SET_INDIRECTION_TABLE;
            for(UINT32 i=0;i<entries;++i)std::memcpy(table+i*sizeof(selected),&selected,sizeof(selected));
            hr=XdpRssSet(adapter,cfg,bytes);
            std::fprintf(stderr,"WBD_XDP_RSS_SET_TABLE hr=0x%08lx entries=%u\n",(unsigned long)hr,entries);
            if(SUCCEEDED(hr)){
                bytes=sizeof(buf);
                std::memset(buf,0,sizeof(buf));
                hr=XdpRssGet(adapter,cfg,&bytes);
                std::fprintf(stderr,"WBD_XDP_RSS_GET_AFTER hr=0x%08lx bytes=%u hash=%u table_bytes=%u\n",
                    (unsigned long)hr,bytes,cfg->HashType,unsigned(cfg->IndirectionTableSize));
                if(SUCCEEDED(hr)){
                    if(cfg->IndirectionTableSize!=entries*sizeof(PROCESSOR_NUMBER)||
                       UINT32(cfg->IndirectionTableOffset)+cfg->IndirectionTableSize>bytes)hr=E_FAIL;
                    else{
                        table=buf+cfg->IndirectionTableOffset;
                        for(UINT32 i=0;i<entries;++i){
                            PROCESSOR_NUMBER a{};std::memcpy(&a,table+i*sizeof(a),sizeof(a));
                            if(a.Group!=selected.Group||a.Number!=selected.Number){hr=E_FAIL;break;}
                        }
                    }
                }
            }
            if(FAILED(hr)){
                std::fprintf(stderr,"WBD_XDP_SINGLE_RSS_UNAVAILABLE hr=0x%08lx\n",(unsigned long)hr);
                CloseHandle(adapter);adapter=nullptr;goto fail;
            }
            o->rss_scope=adapter;adapter=nullptr;
            o->single=true;o->count=1;
            std::fprintf(stderr,"WBD_XDP_SINGLE_RSS_READY processors=1 queues=1 entries=%u\n",entries);
        }
    }
    if(adapter){CloseHandle(adapter);adapter=nullptr;}
    // Original worker waits on two additional Stop/Direct handles.
    // Explicit scope of this candidate; never silently omit real queues.
    if(o->count>MaxRxQueues){hr=HRESULT_FROM_WIN32(ERROR_NOT_SUPPORTED);goto fail;}
    o->queues=static_cast<RxQueue*>(HeapAlloc(GetProcessHeap(),HEAP_ZERO_MEMORY,sizeof(RxQueue)*o->count));
    {
        UINT32 backing=o->count*slots;
#ifdef WBD_XDP_PRESSURE_LAB
        o->recycle=!udp&&port_count==1&&o->count>1&&slots==RxSlots&&!std::strcmp(policy,"rx-pool-recycle");
        o->pooled=o->recycle||(!udp&&port_count==1&&o->count>1&&slots==RxSlots&&!std::strcmp(policy,"rx-pool"));
        if(o->pooled){
            o->pool_base=o->recycle?RecycleBase:PoolBase;
            o->pool_next=o->count*o->pool_base;
            o->pool_total=o->pool_next+2*(slots-o->pool_base);
            backing=o->pool_total;
            if(o->recycle){
                o->free_slots=static_cast<UINT32*>(HeapAlloc(GetProcessHeap(),0,size_t(o->pool_total-o->pool_next)*sizeof(UINT32)));
                if(!o->free_slots){hr=E_OUTOFMEMORY;goto fail;}
            }
        }
#endif
        o->umem=static_cast<unsigned char*>(VirtualAlloc(nullptr,size_t(backing)*RxChunk,MEM_RESERVE|MEM_COMMIT,PAGE_READWRITE));
    }
    if(!o->queues||!o->umem){hr=E_OUTOFMEMORY;goto fail;}
    if(o->count>1){
        hr=XdpMapCreate(&o->map,XDP_MAP_TYPE_XSKMAP);if(FAILED(hr))goto fail;
        flags|=XDP_CREATE_PROGRAM_FLAG_ALL_QUEUES;
    }
    for(UINT32 i=0;i<o->count;++i){
        auto* q=&o->queues[i];
        UINT32 first=0,initial=slots,total=slots;
#ifdef WBD_XDP_PRESSURE_LAB
        q->pending_fast=pending_fast;
        q->wake_reuse=o->single&&!std::strcmp(policy,"rx-single-wake");
        if(o->pooled){q->umem=o->umem;first=i*o->pool_base;initial=o->pool_base;total=o->pool_total;}
        else
#endif
        q->umem=o->umem+size_t(i)*slots*RxChunk;
        hr=open_queue(q,index,i,slots,mode,first,initial,total);if(FAILED(hr))goto fail;
        if(o->map){hr=XdpMapInsert(o->map,&i,&q->socket);if(FAILED(hr))goto fail;}
    }
    for(UINT32 i=0;i<port_count;++i){
        auto& rule=rules[i];
        rule.Match=udp?XDP_MATCH_UDP_DST:XDP_MATCH_TCP_DST;
        rule.Pattern.Port=htons(ports[i]);
        rule.Action=XDP_PROGRAM_ACTION_REDIRECT;
        rule.Redirect.TargetType=o->map?XDP_REDIRECT_TARGET_TYPE_XSKMAP_BY_QUEUEID:XDP_REDIRECT_TARGET_TYPE_XSK;
        rule.Redirect.Target=o->map?o->map:o->queues[0].socket;
    }
    if(o->port_set){
        // Official SDK v1.4 supports both families with the SAME pinned
        // mutable port bitmap. Only the selected local IP rule differs.
        auto& rule=rules[0];
        if(ipv6){
            rule.Match=XDP_MATCH_IPV6_TCP_PORT_SET;
            std::memcpy(&rule.Pattern.IpPortSet.Address.Ipv6,rotate_ip,16);
        }else{
            rule.Match=XDP_MATCH_IPV4_TCP_PORT_SET;
            std::memcpy(&rule.Pattern.IpPortSet.Address.Ipv4,rotate_ip,4);
        }
        rule.Pattern.IpPortSet.PortSet.PortSet=reinterpret_cast<const UINT8*>(o->port_set);
    }
    hr=XdpCreateProgram(index,&hook,0,flags,rules,o->port_set?1:port_count,&o->program);if(FAILED(hr))goto fail;
    *result=S_OK;return o;
fail:
    *result=hr;close_rx(o);return nullptr;
}
static bool provider_unavailable(HRESULT hr){
    // Official driver XskBind returns STATUS_NOT_FOUND when no matching
    // RX/TX hook provider exists, or STATUS_NOT_SUPPORTED for capabilities.
    return hr==HRESULT_FROM_WIN32(ERROR_NOT_FOUND)||
           hr==HRESULT_FROM_WIN32(ERROR_NOT_SUPPORTED)||
           hr==static_cast<HRESULT>(0xD0000225u)||
           hr==static_cast<HRESULT>(0xD00000BBu);
}
static int open_carrier(DWORD index,const UINT16* ports,UINT32 count,BOOL udp,void** handles,const UINT8* rotate_ip,bool ipv6){
    UINT32 tx_slots=udp?DnsSlots:Slots;
#ifdef WBD_XDP_PRESSURE_LAB
    if(!udp)tx_slots=lab_value("WBD_XDP_LAB_TX",Slots,1024,2048,2048);
#endif
    // Independent of the pressure-lab build; no impact on DNS TX/RX.
    if(!udp){tx_slots=configured_product_tx_slots(tx_slots);if(!tx_slots)return 0;}
    // Native when the actual interface supports both paths; Generic for
    // ordinary NIC/vEthernet. Never switch one half of an established pair.
    for(UINT32 attempt=0;attempt<2;++attempt){
        const auto mode=attempt==0?XSK_BIND_FLAG_NATIVE:XSK_BIND_FLAG_GENERIC;
        HRESULT status;
        auto* tx=open_tx(index,tx_slots,mode,&status);
        if(tx){
            auto* rx=open_rx(index,ports,count,udp,mode,&status,rotate_ip,ipv6);
            if(rx){
                const char* provider=attempt==0?"native":"generic";
                std::fprintf(stderr,"WBD_XDP_TX_READY ifindex=%lu queue=0 slots=%u chunk=%u provider=%s\n",index,tx_slots,Chunk,provider);
                std::fprintf(stderr,"WBD_XDP_RX_READY ifindex=%lu queues=%u port=%u ports=%u slots_per_queue=%u chunk=%u udp=%u provider=%s\n",index,rx->count,ports[0],count,rx->queues[0].rx.Size,RxChunk,unsigned(udp!=0),provider);
                handles[0]=rx;handles[1]=tx;return 1;
            }
            close_owner(tx);
        }
        if(attempt==0&&provider_unavailable(status)){
            std::fprintf(stderr,"WBD_XDP_NATIVE_UNAVAILABLE ifindex=%lu hr=0x%08lx\n",index,(unsigned long)status);
            continue;
        }
        std::fprintf(stderr,"WBD_XDP_CARRIER_OPEN_FAILED ifindex=%lu port=%u provider=%s hr=0x%08lx\n",index,ports[0],attempt==0?"native":"generic",(unsigned long)status);
        return 0;
    }
    return 0;
}
extern "C" int wbd_xdp_open_carrier(DWORD index,const UINT16* ports,UINT32 count,BOOL udp,void** handles){
    return open_carrier(index,ports,count,udp,handles,nullptr,false);
}
extern "C" int wbd_xdp_open_rotatable_carrier(DWORD index,const UINT8* local4,const UINT16* ports,UINT32 count,void** handles){
    // Private cold API: caller supplies real selected local IPv4 and
    // unique bound original ports. Ordinary carriers remain unchanged.
    if(count!=1&&count!=2&&count!=4)return 0;
    return open_carrier(index,ports,count,FALSE,handles,local4,false);
}
extern "C" int wbd_xdp_open_rotatable_ipv6_carrier(DWORD index,const UINT8* local6,const UINT16* ports,UINT32 count,void** handles){
    if(count!=1&&count!=2&&count!=4)return 0;
    return open_carrier(index,ports,count,FALSE,handles,local6,true);
}
extern "C" int wbd_xdp_rx_is_rotatable(void* raw){
    return static_cast<RxOwner*>(raw)->port_set!=nullptr;
}
extern "C" int wbd_xdp_rx_change_port(void* raw,UINT16 port,BOOL add){
    auto* o=static_cast<RxOwner*>(raw);
    if(!o->port_set||!port)return 0;
    UINT32 free_slot=MaxLivePorts,slot=MaxLivePorts;
    for(UINT32 i=0;i<MaxLivePorts;++i){
        if(o->ports[i]==INVALID_SOCKET){if(free_slot==MaxLivePorts)free_slot=i;}
        else if(o->port_numbers[i]==port)slot=i;
    }
    if(add){
        if(slot!=MaxLivePorts||free_slot==MaxLivePorts)return 0;
        SOCKET p=reserve_port(port,FALSE);
        if(p==INVALID_SOCKET)return 0;
        o->ports[free_slot]=p;o->port_numbers[free_slot]=port;
        change_port_bit(o,port,true);
    }else{
        if(slot==MaxLivePorts)return 0;
        change_port_bit(o,port,false);
        closesocket(o->ports[slot]);
        o->ports[slot]=INVALID_SOCKET;o->port_numbers[slot]=0;
    }
    std::fprintf(stderr,"WBD_XDP_RX_PORT_CHANGE port=%u add=%u same_program_umem=1\n",port,unsigned(add!=0));
    return 1;
}
extern "C" size_t wbd_xdp_rx_borrow(void* raw,RxFrame* frames,size_t max){
    auto* o=static_cast<RxOwner*>(raw);
    UINT32 id=o->next;
#ifdef WBD_XDP_PRESSURE_LAB
    if(max>o->quantum)max=o->quantum;
#endif
    // One ready quantum per queue, no cross-queue copies or queued
    // intermediate packets. Empty queues cost only a ring index read.
    for(UINT32 scan=0;scan<o->count;++scan){
        auto* q=&o->queues[id];
        UINT32 n=XskRingConsumerReserve(&q->rx,static_cast<UINT32>(max),&o->batch_index);
        if(n){
            o->batch_queue=id;o->batch_count=n;
            o->next=id+1==o->count?0:id+1;
            UINT64 bytes=0;
            for(UINT32 i=0;i<n;++i){
                auto* d=static_cast<XSK_BUFFER_DESCRIPTOR*>(XskRingGetElement(&q->rx,o->batch_index+i));
                bytes+=d->Length;
                frames[i]={q->umem+d->Address.BaseAddress+d->Address.Offset,d->Length};
            }
            q->received+=n;q->received_bytes+=bytes;++q->batches;
#ifdef WBD_XDP_PRESSURE_LAB
            q->sampled=(q->batches&255)==0;
            if(q->sampled){
                ++q->samples;
                UINT32 ready=ReadUInt32Acquire(q->rx.SharedProducer)-*q->rx.SharedConsumer;
                if(ready>q->peak_ready)q->peak_ready=ready;
                if(o->pooled){
                    const auto* d=static_cast<XSK_BUFFER_DESCRIPTOR*>(XskRingGetElement(&q->rx,o->batch_index));
                    if(d->Address.BaseAddress>=UINT64(o->count)*o->pool_base*RxChunk)++q->expanded_samples;
                }
                QueryPerformanceCounter(&q->held_at);
            }
#endif
            return n;
        }
        if(++id==o->count)id=0;
    }
    o->batch_count=0;return 0;
}
extern "C" int wbd_xdp_rx_release(void* raw){
    auto* o=static_cast<RxOwner*>(raw);
    auto* q=&o->queues[o->batch_queue];
    UINT32 n=o->batch_count,fi;
    if(!n)return 1;
#ifdef WBD_XDP_PRESSURE_LAB
    // Only RX-returned descriptors can be lent to another queue. Fill
    // entries already visible to the driver are never withdrawn.
    UINT32 extra=0,give=0;
    if(o->recycle){
        const UINT32 ready=ReadUInt32Acquire(q->rx.SharedProducer)-*q->rx.SharedConsumer;
        if(n>=32&&ready>=q->posted/4&&q->posted<o->slots){
            q->low_batches=0;
            extra=q->posted;
            if(extra>o->slots-q->posted)extra=o->slots-q->posted;
            const UINT32 free=o->pool_total-o->pool_next+o->free_count;
            if(extra>free)extra=free;
        }else if(q->posted>o->pool_base&&ready<=q->posted/8){
            if(q->low_batches<64)++q->low_batches;
            if(q->low_batches==64){
                give=q->posted-o->pool_base;
                if(give>n)give=n;
            }
        }else q->low_batches=0;
    }else if(o->pooled&&q->posted<o->slots&&o->pool_next<o->pool_total){
        UINT32 target=q->posted;
        if(q->posted==PoolBase&&q->received==n)target=PoolWarm;
        else if(n>=32&&ReadUInt32Acquire(q->rx.SharedProducer)-*q->rx.SharedConsumer>=q->posted/2)
            target=o->slots;
        extra=target-q->posted;
        const UINT32 unused=o->pool_total-o->pool_next;
        if(extra>unused)extra=unused;
    }
    const UINT32 repost=n-give,publish=repost+extra;
    if(publish&&XskRingProducerReserve(&q->fill,publish,&fi)!=publish)return 0;
#else
    if(XskRingProducerReserve(&q->fill,n,&fi)!=n)return 0;
#endif
#ifdef WBD_XDP_PRESSURE_LAB
    for(UINT32 i=0;i<repost;++i){
#else
    for(UINT32 i=0;i<n;++i){
#endif
        auto* d=static_cast<XSK_BUFFER_DESCRIPTOR*>(XskRingGetElement(&q->rx,o->batch_index+i));
        *static_cast<UINT64*>(XskRingGetElement(&q->fill,fi+i))=d->Address.BaseAddress;
    }
#ifdef WBD_XDP_PRESSURE_LAB
    for(UINT32 i=repost;i<n;++i){
        const auto* d=static_cast<XSK_BUFFER_DESCRIPTOR*>(XskRingGetElement(&q->rx,o->batch_index+i));
        o->free_slots[o->free_count++]=static_cast<UINT32>(d->Address.BaseAddress/RxChunk);
    }
#endif
    XskRingConsumerRelease(&q->rx,n);
#ifdef WBD_XDP_PRESSURE_LAB
    for(UINT32 i=0;i<extra;++i){
        const UINT32 slot=o->free_count?o->free_slots[--o->free_count]:o->pool_next++;
        *static_cast<UINT64*>(XskRingGetElement(&q->fill,fi+repost+i))=UINT64(slot)*RxChunk;
    }
    q->posted=q->posted-give+extra;
    q->borrowed_chunks+=extra;q->returned_chunks+=give;
    if(q->posted>q->peak_posted)q->peak_posted=q->posted;
    if(publish)XskRingProducerSubmit(&q->fill,publish);
    if(q->sampled){
        LARGE_INTEGER now;QueryPerformanceCounter(&now);
        UINT64 ticks=UINT64(now.QuadPart-q->held_at.QuadPart);
        if(ticks>q->max_hold_ticks)q->max_hold_ticks=ticks;
        q->sampled=false;
    }
#else
    XskRingProducerSubmit(&q->fill,n);
#endif
    o->batch_count=0;
    return !XskRingProducerNeedPoke(&q->fill)||SUCCEEDED(rx_poke(q));
}
// Only called after the worker finds no ready descriptors. Pending waits
// on other queues survive a wake, including the original Go→Rust handoff.
extern "C" int wbd_xdp_rx_events_after_wait(void* raw,HANDLE* events,UINT32 signaled){
    auto* o=static_cast<RxOwner*>(raw);
    for(UINT32 i=0;i<o->count;++i){
        auto* q=&o->queues[i];
        HRESULT hr=arm_queue(q,signaled==i+1);
        if(FAILED(hr)){std::fprintf(stderr,"WBD_XDP_RX_NOTIFY_FAILED queue=%u hr=0x%08lx\n",i,(unsigned long)hr);return -1;}
        events[i]=q->event;
    }
    return static_cast<int>(o->count);
}
extern "C" int wbd_xdp_rx_events(void* raw,HANDLE* events){
    return wbd_xdp_rx_events_after_wait(raw,events,0);
}
// Cold calls borrow the same per-queue descriptors, one at a time for the
// existing Go decoder. The bounded wait owns no Go pointer, and all native
// overlapped events remain valid in the same owner after reader join.
extern "C" int wbd_xdp_rx_cold_read(void* raw,unsigned char* dst,size_t cap){
    RxFrame f{};
    if(!wbd_xdp_rx_borrow(raw,&f,1)){
        HANDLE events[MaxRxQueues];
        int n=wbd_xdp_rx_events(raw,events);
        if(n<=0)return -1;
        DWORD status=WaitForMultipleObjects(static_cast<DWORD>(n),events,FALSE,50);
        if(status==WAIT_TIMEOUT)return 0;
        if(status==WAIT_FAILED)return -1;
        if(!wbd_xdp_rx_borrow(raw,&f,1))return 0;
    }
    int n=f.len<=cap?static_cast<int>(f.len):-1;
    if(n>0)std::memcpy(dst,f.data,f.len);
    return wbd_xdp_rx_release(raw)?n:-1;
}
extern "C" void wbd_xdp_rx_close(void* raw){
    auto* o=static_cast<RxOwner*>(raw);
    UINT64 received=0,batches=0,waits=0,dropped=0,truncated=0,received_bytes=0;
    HRESULT result=S_OK;
#ifdef WBD_XDP_PRESSURE_LAB
    UINT64 pending_skips=0,event_checks=0,expanded_samples=0;
    UINT32 max_posted=0,total_posted=0;
    UINT64 borrowed=0,returned=0;
#endif
    for(UINT32 i=0;i<o->count;++i){
        auto* q=&o->queues[i];
        XSK_STATISTICS s{};UINT32 size=sizeof(s);
        HRESULT hr=XskGetSockopt(q->socket,XSK_SOCKOPT_STATISTICS,&s,&size);
        if(FAILED(hr))result=hr;
        received+=q->received;batches+=q->batches;waits+=q->waits;received_bytes+=q->received_bytes;
        dropped+=s.RxDropped;truncated+=s.RxTruncated;
#ifdef WBD_XDP_PRESSURE_LAB
        pending_skips+=q->pending_skips;event_checks+=q->event_checks;
        expanded_samples+=q->expanded_samples;
        if(q->peak_posted>max_posted)max_posted=q->peak_posted;
        total_posted+=q->posted;borrowed+=q->borrowed_chunks;returned+=q->returned_chunks;
        if(q->received){
            LARGE_INTEGER frequency;QueryPerformanceFrequency(&frequency);
            UINT64 us=q->max_hold_ticks*1000000/frequency.QuadPart;
            std::fprintf(stderr,"WBD_XDP_RX_LAB queue=%u slots=%u quantum=%u samples=%llu peak_ready_sampled=%u max_batch_hold_sampled_us=%llu\n",i,o->slots,o->quantum,q->samples,q->peak_ready,us);
        }
#endif
        if(q->received||s.RxDropped||s.RxTruncated)
            std::fprintf(stderr,"WBD_XDP_RX_QUEUE_STOP queue=%u received=%llu batches=%llu waits=%llu dropped=%llu truncated=%llu received_bytes=%llu\n",i,q->received,q->batches,q->waits,s.RxDropped,s.RxTruncated,q->received_bytes);
    }
#ifdef WBD_XDP_PRESSURE_LAB
    if(o->port_count==1&&o->slots!=DnsSlots){
        std::fprintf(stderr,"WBD_XDP_RX_WAKE_LAB enabled=%u reused=%llu event_checks=%llu\n",o->queues[0].wake_reuse?1u:0u,o->queues[0].wake_reused,event_checks);
        std::fprintf(stderr,"WBD_XDP_RX_PENDING_LAB enabled=%u skipped=%llu event_checks=%llu\n",o->queues[0].pending_fast?1u:0u,pending_skips,event_checks);
        std::fprintf(stderr,"WBD_XDP_RX_POOL_STOP enabled=%u recycle=%u single=%u backing_bytes=%llu posted=%u max_queue_posted=%u expanded_samples=%llu reserve_remaining=%u borrowed=%llu returned=%llu base=%u queues=%u\n",
            o->pooled?1u:0u,o->recycle?1u:0u,o->single?1u:0u,UINT64(o->pooled?o->pool_total:o->count*o->slots)*RxChunk,
            total_posted,max_posted,expanded_samples,o->pooled?o->pool_total-o->pool_next+o->free_count:0,borrowed,returned,o->pooled?o->pool_base:o->slots,o->count);
    }
#endif
    std::fprintf(stderr,"WBD_XDP_RX_STOP received=%llu batches=%llu waits=%llu dropped=%llu truncated=%llu stats_hr=0x%08lx queues=%u received_bytes=%llu\n",received,batches,waits,dropped,truncated,(unsigned long)result,o->count,received_bytes);
    close_rx(o);
}
extern "C" int wbd_xdp_tx_cold_write(void* raw,const unsigned char* bytes,size_t len){
    unsigned char* dst=nullptr;
    if(len>Chunk||!wbd_xdp_tx_reserve(raw,1,&dst))return 0;
    std::memcpy(dst,bytes,len);
    return wbd_xdp_tx_publish(raw,&len,1);
}
// Cold-only actual v1.4 driver API readback; no interface bind.
extern "C" int wbd_xdp_driver_status(){
    HANDLE xsk=nullptr,map=nullptr;
    HRESULT hr=XskCreate(&xsk);
    if(FAILED(hr))return hr;
    hr=XdpMapCreate(&map,XDP_MAP_TYPE_XSKMAP);
    if(map)CloseHandle(map);
    CloseHandle(xsk);
    return hr;
}
#endif // WBD_XDP_NATIVE_TRIAL
