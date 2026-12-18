#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <stdio.h>
typedef int32_t NTSTATUS;
typedef bool BOOLEAN;
typedef unsigned ULONG;
#define _In_
#define NT_SUCCESS(n) ((n) >= 0)
#define STATUS_SUCCESS ((NTSTATUS)0)
#define STATUS_NOT_SUPPORTED ((NTSTATUS)0xC00000BBu)
#define STATUS_NDIS_INVALID_OID ((NTSTATUS)0xC0230017u)
#define NDIS_STATUS_INVALID_OID ((NTSTATUS)0xC0010017u)
#define STATUS_NO_MEMORY ((NTSTATUS)0xC0000017u)
#define STATUS_ACCESS_DENIED ((NTSTATUS)0xC0000022u)
#define STATUS_BUFFER_TOO_SMALL ((NTSTATUS)0xC0000023u)
#define OID_GEN_RECEIVE_SCALE_CAPABILITIES 1
#define OID_GEN_RECEIVE_SCALE_PARAMETERS 2
#define XDP_OID_REQUEST_INTERFACE_REGULAR 0
#define NdisRequestQueryInformation 0
#define NDIS_OBJECT_TYPE_RSS_CAPABILITIES 1
#define NDIS_RECEIVE_SCALE_CAPABILITIES_REVISION_1 1
#define NDIS_SIZEOF_RECEIVE_SCALE_CAPABILITIES_REVISION_1 sizeof(NDIS_RECEIVE_SCALE_CAPABILITIES)
#define NonPagedPoolNxCacheAligned 0
#define NonPagedPoolNx 0
#define PagedPool 0
#define POOLTAG_RSS 0
#define max(a,b) ((a)>(b)?(a):(b))
typedef struct { unsigned Type, Revision, Size; } HDR;
typedef struct { HDR Header; ULONG NumberOfReceiveQueues; } NDIS_RECEIVE_SCALE_CAPABILITIES;
typedef struct { ULONG Marker; } NDIS_RECEIVE_SCALE_PARAMETERS;
typedef struct { unsigned v; } XDP_LWF_GENERIC_RSS_QUEUE;
typedef struct { XDP_LWF_GENERIC_RSS_QUEUE *Queues; } XDP_LWF_GENERIC_RSS_CLEANUP;
typedef struct { unsigned QueueIndex; } RSS_INDIRECTION_ENTRY;
typedef struct { unsigned IndirectionMask; RSS_INDIRECTION_ENTRY Entries[2]; } XDP_LWF_GENERIC_INDIRECTION_TABLE;
typedef struct { unsigned unused; } XDP_LWF_GENERIC_INDIRECTION_STORAGE;
typedef struct { ULONG QueueCount; XDP_LWF_GENERIC_RSS_QUEUE *Queues; XDP_LWF_GENERIC_RSS_CLEANUP *QueueCleanup; XDP_LWF_GENERIC_INDIRECTION_TABLE *IndirectionTable; } XDP_LWF_GENERIC_RSS;
typedef struct { XDP_LWF_GENERIC_RSS Rss; int Lock; int NdisFilterHandle; } XDP_LWF_GENERIC;
static size_t blocks, requests, applies, allocation_calls, fail_alloc_at;
static NTSTATUS outcomes[3];
static void *ExAllocatePoolZero(int a, size_t b,int c){(void)a;(void)c; if(++allocation_calls==fail_alloc_at)return NULL;void *p=calloc(1,b);if(p)blocks++;return p;}
static void ExFreePoolWithTag(void*p,int q){(void)q;if(p){assert(blocks);--blocks;free(p);}}
static void RtlAcquirePushLockExclusive(int *p){assert(!*p);*p=1;}
static void RtlReleasePushLockExclusive(int *p){assert(*p==1);*p=0;}
static void XdpGenericRssCleanup(XDP_LWF_GENERIC *g){ExFreePoolWithTag(g->Rss.Queues,0);ExFreePoolWithTag(g->Rss.QueueCleanup,0);ExFreePoolWithTag(g->Rss.IndirectionTable,0);g->Rss=(XDP_LWF_GENERIC_RSS){0};}
static void XdpGenericRssFreeIndirection(XDP_LWF_GENERIC_INDIRECTION_STORAGE *i){(void)i;}
static NTSTATUS XdpGenericRssCreateIndirection(XDP_LWF_GENERIC *g, NDIS_RECEIVE_SCALE_PARAMETERS *p, ULONG n, XDP_LWF_GENERIC_INDIRECTION_STORAGE *i){(void)i;assert(g->Rss.QueueCount==4 && n==sizeof(*p) && p->Marker==42);return STATUS_SUCCESS;}
static void XdpGenericRssApplyIndirection(XDP_LWF_GENERIC *g,XDP_LWF_GENERIC_INDIRECTION_STORAGE *i){(void)i;applies++;g->Rss.IndirectionTable->IndirectionMask=1;g->Rss.IndirectionTable->Entries[1].QueueIndex=1;}
static NTSTATUS XdpLwfOidInternalRequest(int h,int f,int r,int oid,void *p, size_t n,int a,int b,ULONG *length){
(void)h;(void)f;(void)r;(void)a;(void)b;assert(requests<3);
size_t step=requests++; NTSTATUS s=outcomes[step]; *length=0;
if(step==0){assert(oid==OID_GEN_RECEIVE_SCALE_CAPABILITIES && n==sizeof(NDIS_RECEIVE_SCALE_CAPABILITIES)); if(NT_SUCCESS(s)){NDIS_RECEIVE_SCALE_CAPABILITIES *cap=p;cap->Header=(HDR){1,1,sizeof(*cap)};cap->NumberOfReceiveQueues=4;*length=sizeof(*cap);}}
else {assert(oid==OID_GEN_RECEIVE_SCALE_PARAMETERS); if(step==1){assert(p==NULL && n==0); if(s==STATUS_BUFFER_TOO_SMALL)*length=sizeof(NDIS_RECEIVE_SCALE_PARAMETERS);} else {assert(p && n==sizeof(NDIS_RECEIVE_SCALE_PARAMETERS));if(NT_SUCCESS(s)){((NDIS_RECEIVE_SCALE_PARAMETERS*)p)->Marker=42;*length=(ULONG)n;}}}
return s;}
#include "rss_impl.inc"
static void run(NTSTATUS caps, NTSTATUS size, NTSTATUS data, size_t alloc_fail, NTSTATUS expect, unsigned queues, unsigned map_applied, size_t reqs){
    XDP_LWF_GENERIC g={0}; outcomes[0]=caps;outcomes[1]=size;outcomes[2]=data;requests=applies=allocation_calls=0;fail_alloc_at=alloc_fail;
    assert(XdpGenericRssInitialize(&g)==expect);
    assert(g.Lock==0 && requests==reqs && applies==map_applied && g.Rss.QueueCount==queues);
    if(queues){assert(g.Rss.IndirectionTable->Entries[0].QueueIndex==0);assert(g.Rss.IndirectionTable->IndirectionMask==map_applied);}
    XdpGenericRssCleanup(&g);assert(blocks==0);
}
int main(void){
    const NTSTATUS unsup[]={STATUS_NOT_SUPPORTED, NDIS_STATUS_INVALID_OID, STATUS_NDIS_INVALID_OID};
    run(0,STATUS_BUFFER_TOO_SMALL,0,0,0,4,1,3);
    for(unsigned i=0;i<3;i++){
        run(unsup[i],STATUS_NOT_SUPPORTED,0,0,0,1,0,2);
        run(0,unsup[i],0,0,0,4,0,2);
        run(0,STATUS_BUFFER_TOO_SMALL,unsup[i],0,0,4,0,3);
    }
    run(STATUS_ACCESS_DENIED,0,0,0,STATUS_ACCESS_DENIED,0,0,1);
    run(0,STATUS_ACCESS_DENIED,0,0,STATUS_ACCESS_DENIED,0,0,2);
    run(0,STATUS_BUFFER_TOO_SMALL,STATUS_ACCESS_DENIED,0,STATUS_ACCESS_DENIED,0,0,3);
    for(size_t i=1;i<=4;i++)run(0,STATUS_BUFFER_TOO_SMALL,0,i,STATUS_NO_MEMORY,0,0,i==4?2:1);
    puts("17 RSS-init cases: full RSS, optional statuses at each query, unrelated denied statuses, allocation failures, cleanup");
    return 0;
}

