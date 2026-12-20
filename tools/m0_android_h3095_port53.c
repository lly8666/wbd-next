#include <arpa/inet.h>
#include <netinet/in.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

int main(void) {
    int sockets[4],n=0;
    for (int i=0;i<2;i++) for (int stream=0;stream<2;stream++) {
        int af=i?AF_INET6:AF_INET,one=1;
        int s=socket(af,stream?SOCK_STREAM:SOCK_DGRAM,0);
        if (s<0 || setsockopt(s,SOL_SOCKET,SO_REUSEADDR,&one,sizeof(one))) return 2;
        if (i) {
            struct sockaddr_in6 a={.sin6_family=AF_INET6,.sin6_port=htons(53),.sin6_addr=IN6ADDR_ANY_INIT};
            if(setsockopt(s,IPPROTO_IPV6,IPV6_V6ONLY,&one,sizeof(one))||bind(s,(void*)&a,sizeof(a))) {perror("v6 :53");return 3;}
        } else {
            struct sockaddr_in a={.sin_family=AF_INET,.sin_port=htons(53),.sin_addr={.s_addr=INADDR_ANY}};
            if(bind(s,(void*)&a,sizeof(a))) {perror("v4 :53");return 3;}
        }
        if (stream&&listen(s,8)) return 4;
        sockets[n++]=s;
    }
    puts("H3095_PLATFORM_PORT53_READY");
    fflush(stdout);
    while(pause()==0) {}
    for(int i=0;i<n;i++) (void) close(sockets[i]);
    return 0;
}
