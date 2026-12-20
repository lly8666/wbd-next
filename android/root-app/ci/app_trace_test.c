#define APPTRACE_UNIT
#include "../diagnostic/app_trace.c"
#include <assert.h>

static struct tuple fixture4(int proto,unsigned lp,unsigned rp) {
    struct tuple t={.local={.family=AF_INET,.b={10,66,0,130}},
                   .peer={.family=AF_INET,.b={192,0,2,4}},
                   .proto=(uint8_t)proto,.lp=(uint16_t)lp,.rp=(uint16_t)rp};
    return t;
}
static void put_owner(struct tuple t,unsigned uid) {
    struct entry e={.t=t,.uid=uid,.next=by_port[t.lp]};
    rows[row_count]=e;by_port[t.lp]=(int)row_count++;
}
int main(void) {
    (void)open_tap; (void)refresh; (void)report; (void)stamp;
    struct entry e;
    assert(parse_row("  2: 8200420A:8C21 040200C0:01BB 01 00000004:00000008 01:00000002 00000001 10042 0 1234",IPPROTO_TCP,&e));
    assert(e.uid==10042 && e.state==1 && e.txq==4 && e.rxq==8 && e.retr==1);
    assert(tuple_equal(e.t,fixture4(IPPROTO_TCP,35873,443)));
    struct address mapped;
    assert(proc_addr("0000000000000000FFFF0000040200C0",&mapped));
    assert(addr_equal(mapped,e.t.peer));
    assert(!parse_row("  0: 8200420A:8C21 040200C0:01BB 06 00000000:00000000 00:00000000 00000000 0 0 0",IPPROTO_TCP,&e));
    for(unsigned i=0;i<65536;i++)by_port[i]=-1;
    struct tuple good=fixture4(IPPROTO_UDP,35873,443);
    struct tuple weak=good; weak.local=(struct address){.family=AF_INET6};
    weak.rp=0; weak.peer=(struct address){.family=AF_INET6};
    put_owner(weak,10042); unsigned uid;
    assert(lookup(good,&uid)==1 && uid==10042);
    put_owner(weak,10043);
    assert(!lookup(good,&uid));
    put_owner(good,10043);
    assert(lookup(good,&uid)==3 && uid==10043);
    owner[owner_count++]=10042;
    record(good,true,22,0,1);
    for(unsigned i=0;i<FLOWS;i++) assert(!active[i].used);
    put_owner(good,10042);
    assert(!lookup(good,&uid));

    // Input only IP + UDP headers: size uses IP and UDP header fields.
    uint8_t pkt[28]={0x45,0,0,60,0,0,0,0,64,17,0,0,10,66,0,130,
                    192,0,2,4,0x8c,0x21,0x01,0xbb,0,40,0,0};
    struct tuple decoded;
    unsigned bytes,flags;
    assert(decode(pkt,sizeof(pkt),true,&decoded,&bytes,&flags));
    assert(tuple_equal(decoded,good) && bytes==32 && flags==0);
    pkt[7]=1;
    assert(!decode(pkt,sizeof(pkt),true,&decoded,&bytes,&flags));
    puts("H3088_APPTRACE_PARSER_AND_UID_MATCH_PASS");
    return 0;
}

