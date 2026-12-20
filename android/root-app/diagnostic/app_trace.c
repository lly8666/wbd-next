// Android Root App diagnostic helper. Observes the owned IPv4 TUN only.
// No forwarding, socket writes, policy changes, packet dump or key material.
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <inttypes.h>
#include <linux/filter.h>
#include <linux/if_ether.h>
#include <linux/if_packet.h>
#include <net/if.h>
#include <poll.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

#define TUN "wbdv40"
#define OWNERS 3
#define ROWS 8192
#define FLOWS 1024
#define TRACE_MAX_MS 120000
#define SCAN_MS 250
#define REPORT_MS 1000
#define UNKNOWN_MS 550
#define TRACE_LINES 12500

struct address { uint8_t family, b[16]; };
struct tuple { struct address local, peer; uint16_t lp, rp; uint8_t proto; };
struct entry {
    struct tuple t;
    unsigned uid, state, txq, rxq, retr, timer;
    int next;
};
struct flow {
    bool used, pending;
    struct tuple t;
    unsigned uid, confidence, wire_id, syn, synack, rst;
    uint64_t first, last, owner_seen, first_rx_packet, first_rx_data;
    uint64_t out_n, in_n, out_bytes, in_bytes;
};
static struct entry rows[ROWS];
static int by_port[65536];
static struct flow active[FLOWS];
static unsigned owner[OWNERS], owner_count, row_count, missing, wire_id, lines;
static bool row_cut;
static uint64_t seen, unattributed, capacity_lost;
static int64_t relative_zero;

static int64_t boot_ms(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_BOOTTIME, &t) != 0) return -1;
    return (int64_t)t.tv_sec*1000 + t.tv_nsec/1000000;
}
static uint64_t stamp(void) {
    int64_t ms=boot_ms()-relative_zero;
    return ms>0?(uint64_t)ms:0;
}
static bool selected(unsigned uid) {
    for (unsigned i=0;i<owner_count;++i) if (owner[i]==uid) return true;
    return false;
}
static unsigned u16(const uint8_t *p) { return ((unsigned)p[0]<<8)|p[1]; }
static bool addr_equal(struct address a,struct address b) {
    return a.family==b.family && memcmp(a.b,b.b,a.family==AF_INET?4:16)==0;
}
static bool any(struct address a) {
    static const uint8_t zero[16];
    return memcmp(a.b,zero,a.family==AF_INET?4:16)==0;
}
static bool tuple_equal(struct tuple a,struct tuple b) {
    return a.proto==b.proto && a.lp==b.lp && a.rp==b.rp &&
        addr_equal(a.local,b.local) && addr_equal(a.peer,b.peer);
}
static void addr_text(struct address a,char *b,size_t n) {
    if (!inet_ntop(a.family,a.b,b,(socklen_t)n)) snprintf(b,n,"?");
}
static bool proc_addr(const char *s,struct address *a) {
    size_t len=strlen(s);
    if (len!=8 && len!=32) return false;
    *a=(struct address){.family=len==8?AF_INET:AF_INET6};
    // /proc emits each address word in native u32 order.
    for (size_t i=0;i<len/8;++i) {
        char word[9];
        memcpy(word,s+i*8,8); word[8]=0;
        char *end;
        uint32_t w=(uint32_t)strtoul(word,&end,16);
        if (*end) return false;
        memcpy(a->b+i*4,&w,4);
    }
    if (a->family==AF_INET6 && !memcmp(a->b,"\0\0\0\0\0\0\0\0\0\0\xff\xff",12)) {
        memmove(a->b,a->b+12,4);
        memset(a->b+4,0,12);
        a->family=AF_INET;
    }
    return true;
}
static bool parse_row(const char *line, uint8_t proto,struct entry *e) {
    char local[33], remote[33];
    unsigned lp,rp,st,tx,rx,timer,when,retr,uid;
    unsigned long long inode;
    if (sscanf(line," %*u: %32[0-9A-Fa-f]:%x %32[0-9A-Fa-f]:%x %x %x:%x %x:%x %x %u %*u %llu",
               local,&lp,remote,&rp,&st,&tx,&rx,&timer,&when,&retr,&uid,&inode)!=12 ||
        lp==0 || lp>65535 || rp>65535 || !inode) return false;
    *e=(struct entry){.t={.lp=(uint16_t)lp,.rp=(uint16_t)rp,.proto=proto},
        .uid=uid,.state=st,.txq=tx,.rxq=rx,.retr=retr,.timer=timer};
    return proc_addr(local,&e->t.local) && proc_addr(remote,&e->t.peer);
}
static unsigned scan_proc(void) {
    static const char *const names[]={"/proc/net/tcp","/proc/net/tcp6","/proc/net/udp","/proc/net/udp6"};
    row_count=0; row_cut=false;
    for (unsigned i=0;i<65536;++i) by_port[i]=-1;
    unsigned omitted=0;
    for (unsigned i=0;i<4;++i) {
        FILE *f=fopen(names[i],"re");
        if (!f) { omitted|=1u<<i; continue; }
        char line[640];
        while (fgets(line,sizeof(line),f)) {
            struct entry e;
            if (!parse_row(line,i<2?IPPROTO_TCP:IPPROTO_UDP,&e)) continue;
            if (row_count==ROWS) { row_cut=true; break; }
            e.next=by_port[e.t.lp];
            rows[row_count]=e; by_port[e.t.lp]=(int)row_count++;
        }
        if (ferror(f)) omitted|=1u<<i;
        fclose(f);
    }
    return omitted;
}
// Rank exact kernel peer tuple over UDP's unconnected local binding.
// Never label a flow if two different UIDs tie at the best rank.
static unsigned lookup(struct tuple t,unsigned *uid) {
    unsigned top=0,winner=0;
    bool amb=false;
    if (row_cut || (missing & (t.proto==IPPROTO_TCP?3u:12u))) return 0;
    for (int i=by_port[t.lp];i>=0;i=rows[i].next) {
        const struct entry *e=&rows[i];
        if (e->t.proto!=t.proto) continue;
        bool local=addr_equal(e->t.local,t.local);
        if (!local&&!any(e->t.local)) continue;
        unsigned rank=0;
        if (local && e->t.rp==t.rp && addr_equal(e->t.peer,t.peer)) rank=3;
        else if (t.proto==IPPROTO_UDP && !e->t.rp && any(e->t.peer)) rank=local?2:1;
        if (!rank || rank<top) continue;
        if (rank>top) { top=rank; winner=e->uid; amb=false; }
        else if (e->uid!=winner) amb=true;
    }
    if (amb || !top) return 0;
    *uid=winner;
    return top;
}
// TUN's SOCK_DGRAM starts at IP header. The attached kernel filter
// supplies only IPv4 and fixed transport headers. Only lengths are read.
static bool decode(const uint8_t *b,size_t n,bool out,struct tuple *t,unsigned *data,unsigned *flags) {
    if (n<20 || b[0]>>4!=4 || (u16(b+6)&0x1fff)) return false;
    unsigned ip=(b[0]&15)*4u, total=u16(b+2), trans;
    uint8_t proto=b[9];
    if (ip<20 || n<ip+8 || total<ip+8) return false;
    *flags=0;
    if (proto==IPPROTO_TCP) {
        if (n<ip+20 || total<ip+20) return false;
        trans=(b[ip+12]>>4)*4u;
        if (trans<20 || total<ip+trans) return false;
        *flags=b[ip+13];
        *data=total-ip-trans;
    } else if (proto==IPPROTO_UDP) {
        trans=u16(b+ip+4);
        if (trans<8) return false;
        // Use visible fragment length, never add unseen payload.
        *data=(total-ip<trans?total-ip:trans)-8;
    } else return false;
    *t=(struct tuple){.local={.family=AF_INET},.peer={.family=AF_INET},.proto=proto};
    memcpy(t->local.b,b+(out?12:16),4);
    memcpy(t->peer.b,b+(out?16:12),4);
    t->lp=(uint16_t)u16(b+ip+(out?0:2));
    t->rp=(uint16_t)u16(b+ip+(out?2:0));
    return t->lp && t->rp;
}
static const char *protocol(uint8_t proto) { return proto==IPPROTO_TCP?"tcp":"udp"; }
static const char *confidence(unsigned c) { return c==3?"exact_tuple":"unique_udp_bind"; }
static void emit_flow(struct flow *f,uint64_t now) {
    if (!f->pending || !f->uid || lines>=TRACE_LINES) return;
    char a[INET6_ADDRSTRLEN],b[INET6_ADDRSTRLEN];
    addr_text(f->t.local,a,sizeof(a)); addr_text(f->t.peer,b,sizeof(b));
    printf("%" PRIu64 "\tFLOW\t%u\t%u\t%u\t%s\t%s\t%s\t%u\t%s\t%u\t"
        "%" PRIu64 "\t%" PRIu64 "\t%" PRIu64 "\t%" PRIu64 "\t%u\t%u\t%u\t"
        "%" PRIu64 "\t%" PRIu64 "\t%" PRIu64 "\t%" PRIu64 "\n",
        now,f->uid,f->wire_id,f->t.local.family,protocol(f->t.proto),confidence(f->confidence),
        a,f->t.lp,b,f->t.rp,f->first,f->last,f->first_rx_packet,f->first_rx_data,
        f->syn,f->synack,f->rst,f->out_n,f->in_n,f->out_bytes,f->in_bytes);
    ++lines; f->pending=false;
}
static void record(struct tuple t,bool out,unsigned bytes,unsigned flags,uint64_t now) {
    ++seen;
    // Source ports spread unrelated flows across 8 small slots. The key
    // includes full remote tuple; do not collapse QUIC vs TCP fallback.
    unsigned start=((unsigned)t.lp*2654435761u>>(32-7))*8;
    struct flow *found=NULL,*victim=&active[start];
    for (unsigned i=0;i<8;++i) {
        struct flow *f=&active[start+i];
        if (f->used&&tuple_equal(f->t,t)) { found=f; break; }
        if (!f->used || (victim->used&&f->last<victim->last)) victim=f;
    }
    unsigned uid=0,rank=lookup(t,&uid);
    if (rank&&!selected(uid)) {
        if (found) { emit_flow(found,now); *found=(struct flow){0}; }
        return;
    }
    if (found&&found->uid&&(!rank||uid!=found->uid)) {
        // Do not carry socket ownership across close/port reuse.  A recently
        // verified tuple is acceptable until the next snapshot missed it.
        if (rank||now-found->owner_seen>SCAN_MS) {
            emit_flow(found,now); *found=(struct flow){0};
        }
    }
    if (!found) found=victim;
    if (!found->used || !tuple_equal(found->t,t)) {
        if (found->used) {
            if (found->uid) emit_flow(found,now); else ++capacity_lost;
        }
        *found=(struct flow){.used=true,.t=t,.wire_id=++wire_id,.first=now};
    }
    if (rank) {
        if (!found->uid && now-found->first>UNKNOWN_MS) {
            ++unattributed;
            *found=(struct flow){.used=true,.t=t,.wire_id=++wire_id,.first=now};
        }
        found->uid=uid; found->confidence=rank; found->owner_seen=now;
    }
    found->last=now; found->pending=true;
    if (out) {
        ++found->out_n; found->out_bytes+=bytes;
        if (flags&2) ++found->syn;
    } else {
        ++found->in_n; found->in_bytes+=bytes;
        if (!found->first_rx_packet) found->first_rx_packet=now;
        if (!found->first_rx_data && bytes) found->first_rx_data=now;
        if ((flags&18)==18) ++found->synack;
    }
    if (flags&4) ++found->rst;
}
static void refresh(uint64_t now) {
    missing=scan_proc();
    for (unsigned i=0;i<FLOWS;++i) {
        struct flow *f=&active[i];
        if (!f->used) continue;
        unsigned uid=0,rank=lookup(f->t,&uid);
        if (rank&&selected(uid) && (uid==f->uid || (!f->uid&&now-f->first<=UNKNOWN_MS))) {
            f->uid=uid; f->confidence=rank; f->owner_seen=now;
        } else if ((rank&&uid!=f->uid) || (!f->uid&&now-f->last>UNKNOWN_MS) ||
                   (f->uid&&now-f->owner_seen>SCAN_MS)) {
            if (f->uid) emit_flow(f,now); else ++unattributed;
            *f=(struct flow){0};
        }
    }
}
static void report(uint64_t now,int fd,bool final) {
    for (unsigned i=0;i<FLOWS;++i) emit_flow(&active[i],now);
    if (fd>=0 || final) {
        struct tpacket_stats stats={0};
        socklen_t len=sizeof(stats);
        bool have=fd>=0 && getsockopt(fd,SOL_PACKET,PACKET_STATISTICS,&stats,&len)==0;
        printf("%" PRIu64 "\tCAPTURE\tseen=%" PRIu64 "\tunattributed_flows=%" PRIu64
            "\tflow_capacity_lost=%" PRIu64 "\tproc_missing_mask=%u\tproc_truncated=%u"
            "\tpacket_socket=%u\tinterval_drops=%u\tkernel_stats=%u\tline_limit=%u\n",
            now,seen,unattributed,capacity_lost,missing,(unsigned)row_cut,(unsigned)(fd>=0),
            stats.tp_drops,(unsigned)have,(unsigned)(lines>=TRACE_LINES));
    }
    if (lines>=TRACE_LINES) return;
    // Independent view: can include IPv6 sockets which never crossed the
    // TUN or traffic deliberately direct-routed. State/queues, not speed.
    for (unsigned i=0;i<row_count&&lines<TRACE_LINES;++i) {
        const struct entry *e=&rows[i];
        if (!selected(e->uid) || !e->t.rp) continue;
        char a[INET6_ADDRSTRLEN],b[INET6_ADDRSTRLEN];
        addr_text(e->t.local,a,sizeof(a)); addr_text(e->t.peer,b,sizeof(b));
        printf("%" PRIu64 "\tSOCKET\t%u\t%u\t%s\t%s\t%u\t%s\t%u\t%02x\t%u\t%u\t%u\t%u\n",
            now,e->uid,e->t.peer.family,protocol(e->t.proto),a,e->t.lp,b,e->t.rp,
            e->state,e->txq,e->rxq,e->retr,e->timer);
        ++lines;
    }
}
static int open_tap(unsigned idx) {
    int fd=socket(AF_PACKET,SOCK_DGRAM|SOCK_NONBLOCK|SOCK_CLOEXEC,0);
    if (fd<0) return -1;
    // ETH_P_ALL receives local TX as well as RX. The filter returns only
    // IHL + fixed TCP/UDP headers, not app payload, for either direction.
    static struct sock_filter code[]={
        BPF_STMT(BPF_LD|BPF_B|BPF_ABS,0),
        BPF_STMT(BPF_ALU|BPF_AND|BPF_K,0xf0),
        BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K,0x40,0,11),
        BPF_STMT(BPF_LD|BPF_B|BPF_ABS,9),
        BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K,IPPROTO_TCP,1,0),
        BPF_JUMP(BPF_JMP|BPF_JEQ|BPF_K,IPPROTO_UDP,4,8),
        BPF_STMT(BPF_LDX|BPF_B|BPF_MSH,0),
        BPF_STMT(BPF_MISC|BPF_TXA,0),
        BPF_STMT(BPF_ALU|BPF_ADD|BPF_K,20),
        BPF_STMT(BPF_RET|BPF_A,0),
        BPF_STMT(BPF_LDX|BPF_B|BPF_MSH,0),
        BPF_STMT(BPF_MISC|BPF_TXA,0),
        BPF_STMT(BPF_ALU|BPF_ADD|BPF_K,8),
        BPF_STMT(BPF_RET|BPF_A,0),
        BPF_STMT(BPF_RET|BPF_K,0)
    };
    struct sock_fprog filter={.len=15,.filter=code};
    struct sockaddr_ll addr={.sll_family=AF_PACKET,.sll_protocol=htons(ETH_P_ALL),.sll_ifindex=(int)idx};
    if (setsockopt(fd,SOL_SOCKET,SO_ATTACH_FILTER,&filter,sizeof(filter))<0||
        bind(fd,(struct sockaddr*)&addr,sizeof(addr))<0) {
        int why=errno; close(fd); errno=why; return -1;
    }
    return fd;
}
#ifndef APPTRACE_UNIT
int main(int argc,char **argv) {
    if (argc<3||argc>2+OWNERS||geteuid()!=0) return 2;
    char *end;
    relative_zero=strtoll(argv[1],&end,10);
    int64_t begin=boot_ms();
    if (*end||begin<0||relative_zero<=0||relative_zero>begin||begin-relative_zero>20000) return 2;
    for (int i=2;i<argc;++i) {
        unsigned long uid=strtoul(argv[i],&end,10);
        if (*end||uid<10000||uid>1999999) return 2;
        if (!selected((unsigned)uid)) owner[owner_count++]=(unsigned)uid;
    }
    setvbuf(stdout,NULL,_IOLBF,0);
    printf("%" PRIu64 "\tHELPER_READY\tv=1\tmax_ms=%d\n",stamp(),TRACE_MAX_MS);
    uint64_t next_scan=0,next_report=0;
    unsigned bound=0, desired=0;
    bool initialized=false;
    int fd=-1, why=0;
    while (boot_ms()-begin<TRACE_MAX_MS) {
        uint64_t now=stamp();
        if (now>=next_scan) {
            refresh(now);
            next_scan=now+SCAN_MS;
            desired=if_nametoindex(TUN);
            if (!initialized || desired!=bound) {
                initialized=true;
                if (fd>=0) { report(now,fd,false); close(fd); }
                memset(active,0,sizeof(active));
                bound=desired;
                fd=bound?open_tap(bound):-1; why=fd<0&&bound?errno:0;
                printf("%" PRIu64 "\tTUN\tifindex=%u\tstatus=%s\terrno=%d\n",
                       now,bound,fd>=0?"attached":bound?"unavailable":"absent",why);
            }
        }
        if (now>=next_report) { report(now,fd,false); next_report=now+REPORT_MS; }
        struct pollfd in[2]={{STDIN_FILENO,POLLIN,0},{fd,POLLIN,0}};
        int n=poll(in,2,125);
        if (n<0&&errno!=EINTR) break;
        if (in[0].revents&(POLLIN|POLLHUP|POLLERR|POLLNVAL)) break;
        if (fd<0 || !(in[1].revents&POLLIN)) continue;
        for (unsigned i=0;i<256;++i) {
            uint8_t pkt[80];
            struct sockaddr_ll origin;
            socklen_t alen=sizeof(origin);
            ssize_t got=recvfrom(fd,pkt,sizeof(pkt),MSG_DONTWAIT,(struct sockaddr*)&origin,&alen);
            if (got<0) break;
            if (alen<offsetof(struct sockaddr_ll,sll_addr) || origin.sll_ifindex!=(int)bound) continue;
            bool out=origin.sll_pkttype==PACKET_OUTGOING;
            struct tuple t; unsigned data,flags;
            if (decode(pkt,(size_t)got,out,&t,&data,&flags)) record(t,out,data,flags,now);
        }
    }
    report(stamp(),fd,true);
    if (fd>=0) close(fd);
    printf("%" PRIu64 "\tHELPER_END\n",stamp());
    return 0;
}
#endif

