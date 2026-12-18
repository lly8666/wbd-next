/* Stock-userdebug fixture only: bounded owned TUN framing and real data controls. */
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/if.h>
#include <linux/if_tun.h>
#include <poll.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/time.h>
#include <unistd.h>

#define GUEST_TUN "m0l3"
#define INNER_TUN "wbdc0"
#define V6_PEER "fd42:b0d:80::2"
#define V6_SOURCE "fd42:b0d:81::3"
#define V4_ORIGIN "198.19.79.2"
#define V6_ECHO 38197
#define V4_STREAM 38198
#define V4_DGRAM 38199
#define MAX_FRAME 2048

static int fail(const char *step) {
    fprintf(stderr,"FIXTURE_L3_ERROR step=%s errno=%d\n",step,errno);
    return 1;
}
static int exact_read(int fd,void *dst,size_t n) {
    char *p=dst;
    while(n) {
        ssize_t got=read(fd,p,n);
        if(got<0&&errno==EINTR)continue;
        if(got<=0)return -1;
        p+=got;n-=(size_t)got;
    }
    return 0;
}
static int exact_write(int fd,const void *src,size_t n) {
    const char *p=src;
    while(n) {
        ssize_t sent=write(fd,p,n);
        if(sent<0&&errno==EINTR)continue;
        if(sent<=0)return -1;
        p+=sent;n-=(size_t)sent;
    }
    return 0;
}

static int relay(void) {
    int tun=open("/dev/net/tun",O_RDWR|O_CLOEXEC);
    if(tun<0)return fail("OPEN_OWNED_TUN");
    struct stat device={0};
    if(fstat(tun,&device)||!S_ISCHR(device.st_mode))return fail("CHARACTER_TUN_DEVICE");
    struct ifreq req={0};
    memcpy(req.ifr_name,GUEST_TUN,sizeof(GUEST_TUN));
    req.ifr_flags=(short)(IFF_TUN|IFF_NO_PI|IFF_TUN_EXCL);
    if(ioctl(tun,TUNSETIFF,&req))return fail("CREATE_OWNED_L3_TUN");
    fprintf(stderr,"OWNED_GUEST_L3_READY\n");
    struct pollfd fds[2]={{tun,POLLIN,0},{STDIN_FILENO,POLLIN,0}};
    unsigned char packet[MAX_FRAME];
    for(;;) {
        if(poll(fds,2,-1)<0) {
            if(errno==EINTR)continue;
            return fail("POLL_L3");
        }
        if(fds[0].revents&POLLIN) {
            ssize_t n=read(tun,packet,sizeof(packet));
            if(n<0&&errno==EINTR)continue;
            if(n<=0)return fail("READ_OWNED_L3");
            uint16_t length=htons((uint16_t)n);
            if(exact_write(STDOUT_FILENO,&length,sizeof(length))||exact_write(STDOUT_FILENO,packet,(size_t)n))
                return fail("WRITE_OWNED_CHANNEL");
        }
        if(fds[1].revents&(POLLIN|POLLHUP)) {
            uint16_t length=0;
            if(exact_read(STDIN_FILENO,&length,sizeof(length)))break;
            size_t n=ntohs(length);
            if(n<40||n>sizeof(packet)||exact_read(STDIN_FILENO,packet,n)||packet[0]>>4!=6)
                return fail("READ_OWNED_CHANNEL");
            if(write(tun,packet,n)!=(ssize_t)n)return fail("WRITE_OWNED_L3");
        }
    }
    close(tun);
    return 0;
}

static int scoped_socket(int family,int type,const char *device) {
    int fd=socket(family,type|SOCK_CLOEXEC,0);
    if(fd<0)return -1;
    struct timeval limit={.tv_sec=6,.tv_usec=0};
    if(setsockopt(fd,SOL_SOCKET,SO_BINDTODEVICE,device,strlen(device)+1)||
       setsockopt(fd,SOL_SOCKET,SO_RCVTIMEO,&limit,sizeof(limit))||
       setsockopt(fd,SOL_SOCKET,SO_SNDTIMEO,&limit,sizeof(limit))){
        int saved=errno;close(fd);errno=saved;return -1;
    }
    return fd;
}
static int echo6(const char *token) {
    if(strlen(token)!=16||strspn(token,"0123456789abcdef")!=16)return 2;
    int fd=scoped_socket(AF_INET6,SOCK_DGRAM,GUEST_TUN);
    if(fd<0)return fail("SCOPED_V6_SOCKET");
    struct sockaddr_in6 peer={.sin6_family=AF_INET6,.sin6_port=htons(V6_ECHO)}, local={0};
    socklen_t local_len=sizeof(local);
    struct in6_addr wanted;
    if(inet_pton(AF_INET6,V6_PEER,&peer.sin6_addr)!=1||inet_pton(AF_INET6,V6_SOURCE,&wanted)!=1)return 2;
    if(connect(fd,(struct sockaddr *)&peer,sizeof(peer))||
        getsockname(fd,(struct sockaddr *)&local,&local_len)||
        memcmp(&local.sin6_addr,&wanted,sizeof(wanted)))return fail("SCOPED_V6_SOURCE");
    unsigned char data[17];
    if(send(fd,token,16,0)!=16||recv(fd,data,sizeof(data),0)!=16||memcmp(data,token,16))
        return fail("EXACT_V6_ROUNDTRIP");
    puts("OWNED_L3_V6_ECHO_PASS");
    close(fd);
    return 0;
}
static unsigned char sample(size_t off,unsigned salt) {
    return (unsigned char)((off*17+off/251+salt)&255);
}
static int business_one(int type,const char *lease) {
    int fd=scoped_socket(AF_INET,type,INNER_TUN);
    if(fd<0)return fail("INNER_V4_SOCKET");
    const int tcp=type==SOCK_STREAM;
    struct sockaddr_in endpoint={.sin_family=AF_INET,.sin_port=htons(tcp?V4_STREAM:V4_DGRAM)},local={0};
    socklen_t len=sizeof(local);
    struct in_addr wanted;
    if(inet_pton(AF_INET,V4_ORIGIN,&endpoint.sin_addr)!=1||inet_pton(AF_INET,lease,&wanted)!=1)return 2;
    if(connect(fd,(struct sockaddr *)&endpoint,sizeof(endpoint))||
       getsockname(fd,(struct sockaddr *)&local,&len)||
       memcmp(&wanted,&local.sin_addr,sizeof(wanted)))return fail("INNER_V4_LEASE_SOURCE");
    unsigned char bytes[8193];
    if(tcp) {
        for(size_t i=0;i<sizeof(bytes);i++)bytes[i]=sample(i,11);
        if(exact_write(fd,bytes,sizeof(bytes))||shutdown(fd,SHUT_WR)||exact_read(fd,bytes,4099))
            return fail("INNER_V4_TCP_IO");
        for(size_t i=0;i<4099;i++)if(bytes[i]!=sample(i,19))return fail("INNER_V4_TCP_PAYLOAD");
        if(read(fd,bytes,1)!=0)return fail("INNER_V4_TCP_EOF");
        puts("OWNED_L3_V4_TCP_BYTES_EOF_PASS");
    }else{
        const size_t sizes[]={61,1201};
        for(size_t j=0;j<sizeof(sizes)/sizeof(*sizes);j++){
            const size_t n=sizes[j];
            for(size_t i=0;i<n;i++)bytes[i]=sample(i,31+(unsigned)j);
            if(send(fd,bytes,n,0)!=(ssize_t)n||recv(fd,bytes,sizeof(bytes),0)!=(ssize_t)n)
                return fail("INNER_V4_UDP_IO");
            for(size_t i=0;i<n;i++)if(bytes[i]!=(unsigned char)(sample(i,31+(unsigned)j)^0x5a))
                return fail("INNER_V4_UDP_PAYLOAD");
        }
        puts("OWNED_L3_V4_UDP_TWO_SIZES_PASS");
    }
    close(fd);
    return 0;
}

int main(int argc,char **argv) {
    if(argc==2&&!strcmp(argv[1],"relay"))return relay();
    if(argc==3&&!strcmp(argv[1],"echo6"))return echo6(argv[2]);
    if(argc==3&&!strcmp(argv[1],"business4")){
        int rc=business_one(SOCK_STREAM,argv[2]);
        return rc?rc:business_one(SOCK_DGRAM,argv[2]);
    }
    return 2;
}
