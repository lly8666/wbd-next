// Standard Linux impairment for the two TEST-NAMESPACE relay links only.
// No payload capture, emission, system classifier, or use outside the fixture.
#include <linux/bpf.h>
#include <linux/pkt_cls.h>
#define SEC(x) __attribute__((section(x),used))
#define FIELD_UINT(n,v) int (*n)[v]
#define FIELD_TYPE(n,v) v *n
#define INLINE static __inline __attribute__((always_inline))
static void *(*lookup)(const void *,const void *)=(void *)BPF_FUNC_map_lookup_elem;
static long (*load_bytes)(struct __sk_buff *,__u32,void *,__u32)=(void *)BPF_FUNC_skb_load_bytes;
static __u64 (*clock_ns)(void)=(void *)BPF_FUNC_ktime_get_ns;
static void (*lock_row)(struct bpf_spin_lock *)=(void *)BPF_FUNC_spin_lock;
static void (*unlock_row)(struct bpf_spin_lock *)=(void *)BPF_FUNC_spin_unlock;

struct config {__u32 enabled,reverse,client_port,pad;__u64 seed;};
struct meter {
    struct bpf_spin_lock lock;
    __u32 last_lost;
    __u64 all,eligible,dropped,pure,pure_dropped,data,data_dropped,
        pairs,first_missing,both_missing,gso,clock_skew,group,last_ns,open;
};
struct {
    FIELD_UINT(type,BPF_MAP_TYPE_ARRAY);
    FIELD_UINT(max_entries,1);
    FIELD_TYPE(key,__u32);
    FIELD_TYPE(value,struct config);
} loss_config SEC(".maps");
struct {
    FIELD_UINT(type,BPF_MAP_TYPE_ARRAY);
    FIELD_UINT(max_entries,2);
    FIELD_TYPE(key,__u32);
    FIELD_TYPE(value,struct meter);
} loss_meter SEC(".maps");

INLINE __u64 mix(__u64 x){
    x=(x^(x>>30))*0xbf58476d1ce4e5b9ULL;
    x=(x^(x>>27))*0x94d049bb133111ebULL;
    return x^(x>>31);
}
INLINE int packet(struct __sk_buff *skb,__u32 side){
    __u32 zero=0;
    struct config *c=lookup(&loss_config,&zero);
    if (!c||!c->enabled)return TC_ACT_OK;
    __u8 ip[20],tcp[20],proto[2];
    if (load_bytes(skb,12,proto,2)<0||proto[0]!=8||proto[1]!=0||
        load_bytes(skb,14,ip,20)<0||ip[0]>>4!=4||ip[9]!=6||(ip[6]&0x3f)||ip[7])return TC_ACT_OK;
    // RFC 5737 addresses belong exclusively to the two isolated endpoints.
    __u8 a=side?16:12,b=side?12:16;
    if (ip[a]!=192||ip[a+1]!=0||ip[a+2]!=2||ip[a+3]!=2||
        ip[b]!=198||ip[b+1]!=51||ip[b+2]!=100||ip[b+3]!=2)return TC_ACT_OK;
    __u32 ihl=(ip[0]&15)*4;
    if(ihl<20||load_bytes(skb,14+ihl,tcp,20)<0)return TC_ACT_OK;
    __u16 sport=(tcp[0]<<8)|tcp[1],dport=(tcp[2]<<8)|tcp[3];
    if ((side==0&&(sport!=443||dport!=c->client_port))||
        (side==1&&(dport!=443||sport!=c->client_port)))return TC_ACT_OK;
    // Only already-connected data and empty ACKs. No cold or teardown impairment.
    if(tcp[13]&7)return TC_ACT_OK;
    __u32 thl=(tcp[12]>>4)*4,total=(ip[2]<<8)|ip[3];
    if(thl<20||total<ihl+thl||total+14>skb->len)return TC_ACT_OK;
    int data=total>ihl+thl;
    if(!data&&!(tcp[13]&16))return TC_ACT_OK;
    struct meter *m=lookup(&loss_meter,&side);
    if(!m)return TC_ACT_OK;
    __u64 now=clock_ns();
    __u64 seed=c->seed^((__u64)side<<54);
    __u32 rmode=c->reverse;
    int eligible=side ? (rmode==2||rmode==3||(rmode==1&&!data)) : data;
    int paired=(side==0||rmode==2);
    __u32 p=paired?2000:500;
    int lost=0;
    __u32 gso=skb->gso_segs;
    lock_row(&m->lock);
    m->all++;
    if(data)m->data++;else m->pure++;
    if(gso>1){m->gso++;eligible=0;}
    if(eligible){
        m->eligible++;
        if(now<m->last_ns){m->clock_skew++;m->open=0;}
        if(paired&&m->open&&now-m->last_ns<25000){
            __u64 g=mix(seed^m->group);
            lost=mix(g^8)%10000<9730 ? m->last_lost : mix(g^9)%10000<p;
            m->pairs++;
            m->first_missing+=m->last_lost;
            m->both_missing+=m->last_lost&&lost;
            m->open=0;
        }else{
            __u64 g=mix(seed^++m->group);
            lost=mix(g^7)%10000<p;
            m->open=paired;
        }
        m->last_ns=now;
        m->last_lost=lost;
        m->dropped+=lost;
        if(data)m->data_dropped+=lost;else m->pure_dropped+=lost;
    }
    unlock_row(&m->lock);
    return lost?TC_ACT_SHOT:TC_ACT_OK;
}
SEC("classifier/down_pair") int down_pair(struct __sk_buff *skb){return packet(skb,0);}
SEC("classifier/up_ack") int up_ack(struct __sk_buff *skb){return packet(skb,1);}
char LICENSE[] SEC("license")="GPL";
