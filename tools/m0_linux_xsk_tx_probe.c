/* H2800: isolated native TX-only capability witness, not product carrier. */
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <linux/if_xdp.h>
#include <poll.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>
#include <xdp/xsk.h>

enum { N = 64, FRAME = 2048, WIRE = 64 };
static uint16_t csum(const unsigned char *p, unsigned n) {
    unsigned s = 0;
    for (unsigned i = 0; i < n; i += 2) s += (p[i] << 8) | p[i+1];
    while (s >> 16) s = (s & 65535) + (s >> 16);
    return htons((uint16_t)~s);
}
static void put16(unsigned char *p, uint16_t n) { n = htons(n); memcpy(p, &n, 2); }
static void packet(unsigned char *p, unsigned seq) {
    memset(p, 0, WIRE);
    const unsigned char eth[] = {2,0,0,0,0,2, 2,0,0,0,0,1, 8,0};
    memcpy(p, eth, sizeof eth);
    unsigned char *ip = p+14, *udp = ip+20;
    ip[0]=0x45; put16(ip+2, WIRE-14); put16(ip+4, seq);
    ip[8]=64; ip[9]=17; ip[12]=192; ip[13]=0; ip[14]=2; ip[15]=1;
    ip[16]=192; ip[17]=0; ip[18]=2; ip[19]=2;
    uint16_t sum=csum(ip,20); memcpy(ip+10,&sum,2);
    put16(udp,5402); put16(udp+2,5403); put16(udp+4,WIRE-34);
    uint32_t id=htonl(seq); memcpy(udp+8,&id,4);
    memset(udp+12,0x5a,WIRE-46);
}
static int64_t now_ms(void) {
    struct timespec t; clock_gettime(CLOCK_MONOTONIC,&t);
    return (int64_t)t.tv_sec*1000+t.tv_nsec/1000000;
}
static int fail(const char *stage,int rc) {
    fprintf(stderr,"stage=%s rc=%d (%s)\n",stage,rc,strerror(rc<0?-rc:rc));
    return 1;
}
int main(int argc,char **argv) {
    if(argc!=3 || (strcmp(argv[2],"copy") && strcmp(argv[2],"zerocopy"))) return 2;
    int zc=!strcmp(argv[2],"zerocopy");
    void *mem=NULL;
    int rc=posix_memalign(&mem, (size_t)sysconf(_SC_PAGESIZE), N*FRAME);
    if(rc) return fail("alloc",rc);
    struct xsk_umem *umem=NULL; struct xsk_socket *xsk=NULL;
    struct xsk_ring_prod fill={0},tx={0}; struct xsk_ring_cons cq={0};
    struct xsk_umem_config uc={.fill_size=N,.comp_size=N,.frame_size=FRAME};
    rc=xsk_umem__create(&umem,mem,N*FRAME,&fill,&cq,&uc);
    if(rc) {free(mem); return fail("umem",rc);}
    struct xsk_socket_config sc={.rx_size=N,.tx_size=N,
        .libbpf_flags=XSK_LIBBPF_FLAGS__INHIBIT_PROG_LOAD,
        .bind_flags=XDP_USE_NEED_WAKEUP|(zc?XDP_ZEROCOPY:XDP_COPY)};
    rc=xsk_socket__create(&xsk,argv[1],0,umem,NULL,&tx,&sc);
    if(rc) {
        fail("bind",rc); xsk_umem__delete(umem); free(mem); return 77;
    }
    int fd=xsk_socket__fd(xsk);
    struct xdp_options opt={0}; socklen_t olen=sizeof opt;
    if(getsockopt(fd,SOL_XDP,XDP_OPTIONS,&opt,&olen)) return fail("options",errno);
    printf("mode=%s actual_zerocopy=%u\n",argv[2],!!(opt.flags&XDP_OPTIONS_ZEROCOPY));
    if(!!(opt.flags&XDP_OPTIONS_ZEROCOPY)!=zc) return fail("mode_mismatch",EINVAL);
    for(unsigned round=0;round<2;round++) {
        uint32_t i=0, done=0, kick=0, writable_without_cq=0, no_cq=0;
        uint64_t seen=0;
        unsigned free_before=xsk_prod_nb_free(&tx,N);
        if(xsk_ring_prod__reserve(&tx,N,&i)!=N) return fail("tx_reserve",ENOSPC);
        for(unsigned j=0;j<N;j++){
            struct xdp_desc *d=xsk_ring_prod__tx_desc(&tx,i+j);
            packet((unsigned char*)mem+j*FRAME,round*N+j);
            d->addr=j*FRAME;d->len=WIRE;d->options=0;
        }
        xsk_ring_prod__submit(&tx,N);
        int64_t start=now_ms();
        while(done<N && now_ms()-start<3000){
            if(xsk_ring_prod__needs_wakeup(&tx)){
                if(sendto(fd,NULL,0,MSG_DONTWAIT,NULL,0)<0 &&
                   errno!=EAGAIN && errno!=ENOBUFS && errno!=EBUSY && errno!=EINTR)
                    return fail("kick",errno);
                kick++;
            }
            uint32_t ci=0,n=xsk_ring_cons__peek(&cq,N-done,&ci);
            if(!n){
                no_cq++;
                struct pollfd p={.fd=fd,.events=POLLOUT};
                if(poll(&p,1,1)>0 && (p.revents&POLLOUT)) writable_without_cq++;
                /* Diagnostic sampling only; not a proposed production wait. */
                struct timespec t={.tv_nsec=1000000}; nanosleep(&t,NULL);
                continue;
            }
            for(unsigned j=0;j<n;j++){
                uint64_t a=*xsk_ring_cons__comp_addr(&cq,ci+j);
                if(a>=N*FRAME || a%FRAME || (seen&(UINT64_C(1)<<(a/FRAME))))
                    return fail("cq_identity",EINVAL);
                seen|=UINT64_C(1)<<(a/FRAME);
            }
            xsk_ring_cons__release(&cq,n); done+=n;
        }
        printf("round=%u credit_before=%u completed=%u credit_after=%u kicks=%u no_cq_samples=%u pollout_without_cq=%u elapsed_ms=%lld\n",
            round,free_before,done,xsk_prod_nb_free(&tx,N),kick,no_cq,writable_without_cq,(long long)(now_ms()-start));
        if(done!=N || seen!=UINT64_MAX) return fail("completion",ETIMEDOUT);
    }
    struct xdp_statistics st={0}; socklen_t sl=sizeof st;
    if(!getsockopt(fd,SOL_XDP,XDP_STATISTICS,&st,&sl))
        printf("tx_invalid_descs=%llu\n",(unsigned long long)st.tx_invalid_descs);
    xsk_socket__delete(xsk); xsk_umem__delete(umem); free(mem);
    return 0;
}
