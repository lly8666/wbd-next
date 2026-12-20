/* A fixed, isolated benchmark-net fixture. No system policy is changed. */
#include <arpa/inet.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <unistd.h>

static int committed_echo(int stream, const struct in_addr *lease) {
    int fd = socket(AF_INET, stream ? SOCK_STREAM : SOCK_DGRAM, 0);
    if (fd < 0) return 1;
    struct timeval limit = {.tv_sec=5};
    int rc=2;
    if (setsockopt(fd,SOL_SOCKET,SO_RCVTIMEO,&limit,sizeof(limit)) ||
        setsockopt(fd,SOL_SOCKET,SO_SNDTIMEO,&limit,sizeof(limit))) goto out;
    struct sockaddr_in peer = {.sin_family=AF_INET,.sin_port=htons(stream?45925:45923)};
    if (inet_pton(AF_INET,"198.19.79.2",&peer.sin_addr)!=1) goto out;
    rc=3;
    if (connect(fd,(struct sockaddr*)&peer,sizeof(peer))) goto out;
    struct sockaddr_in local={0};
    socklen_t len=sizeof(local);
    rc=4;
    if (getsockname(fd,(struct sockaddr*)&local,&len) ||
        local.sin_addr.s_addr!=lease->s_addr) goto out;
    unsigned char input[137], reply[137];
    size_t size=stream?sizeof(input):47;
    for (size_t i=0;i<size;++i) input[i]=(unsigned char)(i^0x59);
    rc=5;
    if (send(fd,input,size,MSG_NOSIGNAL)!=(ssize_t)size) goto out;
    rc=6;
    size_t received=0;
    do {
        ssize_t n=recv(fd,reply+received,size-received,0);
        if (n<=0) goto out;
        received+=(size_t)n;
    } while (stream && received<size);
    if (received!=size||memcmp(input,reply,size)!=0) goto out;
    if (stream) {
        unsigned char after;
        if (recv(fd,&after,1,0)!=0) goto out;
    }
    rc=0;
out:
    close(fd);
    return rc;
}
int main(int argc, char **argv) {
    struct in_addr lease;
    if (argc!=2||inet_pton(AF_INET,argv[1],&lease)!=1||getuid()>=10000) return 10;
    int udp=committed_echo(0,&lease),tcp=committed_echo(1,&lease);
    printf("system_uid=%d udp_result=%d tcp_result=%d\n",getuid(),udp,tcp);
    return udp||tcp;
}
