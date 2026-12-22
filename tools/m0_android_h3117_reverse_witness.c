// Hosted AVD fixture only. Add/remove two exact IPv4 reverse-query witnesses.
#include <arpa/inet.h>
#include <errno.h>
#include <linux/fib_rules.h>
#include <linux/netlink.h>
#include <linux/rtnetlink.h>
#include <netinet/in.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

struct rule_message { struct nlmsghdr header; struct fib_rule_hdr rule; char attrs[256]; };
static int attr(struct rule_message *m, uint16_t type, const void *data, size_t n) {
    size_t begin = NLMSG_ALIGN(m->header.nlmsg_len), end = begin + RTA_ALIGN(RTA_LENGTH(n));
    if (end > sizeof(*m)) return -1;
    struct rtattr *r = (void *)((char *)m + begin);
    r->rta_type = type;
    r->rta_len = RTA_LENGTH(n);
    memcpy(RTA_DATA(r), data, n);
    m->header.nlmsg_len = end;
    return 0;
}
int main(int argc, char **argv) {
    if (argc != 4 || (strcmp(argv[1],"add") && strcmp(argv[1],"del"))) return 2;
    int add = !strcmp(argv[1],"add");
    uint8_t proto = !strcmp(argv[2],"udp") ? IPPROTO_UDP : !strcmp(argv[2],"tcp") ? IPPROTO_TCP : 0;
    char *end = NULL;
    unsigned long n = strtoul(argv[3], &end, 10);
    if (!proto || !end || *end || n < 1001 || n > 2048) return 2;
    uint32_t table = (uint32_t)n, priority = proto == IPPROTO_UDP ? 8378 : 8379;
    struct in_addr local, upstream;
    if (inet_pton(AF_INET,"10.248.79.3",&local) != 1 || inet_pton(AF_INET,"10.248.79.2",&upstream) != 1) return 2;
    struct rule_message m = {0};
    m.header.nlmsg_len = NLMSG_LENGTH(sizeof(m.rule));
    m.header.nlmsg_type = add ? RTM_NEWRULE : RTM_DELRULE;
    m.header.nlmsg_flags = NLM_F_REQUEST | NLM_F_ACK | (add ? NLM_F_CREATE | NLM_F_EXCL : 0);
    m.header.nlmsg_seq = 1;
    m.rule.family = AF_INET;
    m.rule.src_len = m.rule.dst_len = 32;
    m.rule.action = FR_ACT_TO_TBL;
    struct fib_rule_uid_range uid = {0, 0};
    struct fib_rule_port_range port = {53, 53};
    if (attr(&m,FRA_PRIORITY,&priority,sizeof(priority)) || attr(&m,FRA_TABLE,&table,sizeof(table)) ||
        attr(&m,FRA_SRC,&local,sizeof(local)) || attr(&m,FRA_DST,&upstream,sizeof(upstream)) ||
        attr(&m,FRA_IIFNAME,"lo",3) || attr(&m,FRA_UID_RANGE,&uid,sizeof(uid)) ||
        attr(&m,FRA_IP_PROTO,&proto,sizeof(proto)) || attr(&m,FRA_DPORT_RANGE,&port,sizeof(port))) return 3;
    int fd = socket(AF_NETLINK, SOCK_RAW | SOCK_CLOEXEC, NETLINK_ROUTE);
    if (fd < 0) { perror("socket"); return 4; }
    struct sockaddr_nl kernel = {.nl_family = AF_NETLINK};
    if (sendto(fd,&m,m.header.nlmsg_len,0,(struct sockaddr *)&kernel,sizeof(kernel)) < 0) {
        perror("sendto"); close(fd); return 5;
    }
    struct { struct nlmsghdr h; struct nlmsgerr e; char rest[512]; } ack;
    ssize_t got = recv(fd,&ack,sizeof(ack),0);
    close(fd);
    if (got < (ssize_t)NLMSG_LENGTH(sizeof(ack.e)) || ack.h.nlmsg_type != NLMSG_ERROR || ack.h.nlmsg_seq != 1) return 6;
    if (ack.e.error) { errno = -ack.e.error; perror("exact reverse selector"); return 7; }
    return 0;
}
