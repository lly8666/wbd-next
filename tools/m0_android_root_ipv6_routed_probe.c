/* Query a stock test Network's actual Bionic socket mark; optional owned UDP echo. */
#include <android/multinetwork.h>
#include <arpa/inet.h>
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <unistd.h>

#ifndef SO_MARK
#define SO_MARK 36
#endif

static int fail(const char *stage) {
    fprintf(stderr, "FIXTURE_ERROR stage=%s errno=%d\n", stage, errno);
    return 1;
}

int main(int argc, char **argv) {
    if (argc != 2 && argc != 4) return 2;
    char *end = NULL;
    errno = 0;
    unsigned long long handle = strtoull(argv[1], &end, 10);
    if (errno || !handle || !end || *end || argv[1][0]<'1' || argv[1][0]>'9') return 2;
    int fd = socket(AF_INET6, SOCK_DGRAM | SOCK_CLOEXEC, 0);
    if (fd < 0) return fail("IPV6_DGRAM");
    if (android_setsocknetwork((net_handle_t)handle, fd)) return fail("ANDROID_SET_SOCKET_NETWORK");
    uint32_t mark = 0;
    socklen_t mark_len = sizeof(mark);
    if (getsockopt(fd, SOL_SOCKET, SO_MARK, &mark, &mark_len) || !mark || mark_len != sizeof(mark))
        return fail("OWNED_SOCKET_MARK");
    if (argc == 2) {
        printf("MARK=0x%x\n", mark);
        close(fd);
        return 0;
    }

    struct sockaddr_in6 endpoint = {.sin6_family=AF_INET6, .sin6_port=htons(38197)};
    if (strcmp(argv[2],"fd42:b0d:79::2") && strcmp(argv[2],"fd42:b0d:80::2")) return 2;
    if (inet_pton(AF_INET6,argv[2],&endpoint.sin6_addr)!=1) return 2;
    const char *token=argv[3];
    if (strlen(token)!=16 || strspn(token,"0123456789abcdef")!=16) return 2;
    struct timeval limit={.tv_sec=3,.tv_usec=0};
    if (setsockopt(fd,SOL_SOCKET,SO_RCVTIMEO,&limit,sizeof(limit))) return fail("TIMEOUT_SETUP");
    if (connect(fd,(const struct sockaddr*)&endpoint,sizeof(endpoint))) return fail("OWNED_ECHO_CONNECT");
    struct sockaddr_in6 local={0};
    socklen_t local_len=sizeof(local);
    if (getsockname(fd,(struct sockaddr*)&local,&local_len) || local.sin6_family!=AF_INET6)
        return fail("OWNED_ECHO_SOURCE");
    char address[INET6_ADDRSTRLEN];
    if (!inet_ntop(AF_INET6,&local.sin6_addr,address,sizeof(address))) return fail("SOURCE_FORMAT");
    if (send(fd,token,16,0)!=16) return fail("OWNED_ECHO_SEND");
    char reply[17];
    if (recv(fd,reply,sizeof(reply),0)!=16 || memcmp(reply,token,16)) return fail("OWNED_ECHO_RECEIVE");
    printf("ECHO=PASS MARK=0x%x SOURCE=%s\n",mark,address);
    close(fd);
    return 0;
}
