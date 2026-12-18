#define _GNU_SOURCE
#include <errno.h>
#include <linux/if_tun.h>
#include <net/if.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

#define CHECK(x, stage) do { if (!(x)) { fprintf(stderr, "FAILED_%s errno=%d\n", stage, errno); return 1; } } while (0)

int main(int argc, char **argv) {
    alarm(35);
    CHECK(argc == 3 && getuid() == 0, "OWNED_ROOT");
    unsigned uid = (unsigned)strtoul(argv[2], NULL, 10);
    CHECK(uid >= 10000 && strlen(argv[1]) < sizeof(((struct sockaddr_un *)0)->sun_path)-1, "INPUT");
    int listener = socket(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0);
    CHECK(listener >= 0, "SOCKET");
    struct sockaddr_un endpoint = {.sun_family = AF_UNIX};
    memcpy(endpoint.sun_path + 1, argv[1], strlen(argv[1]));
    CHECK(bind(listener, (void *)&endpoint, offsetof(struct sockaddr_un, sun_path)+1+strlen(argv[1])) == 0, "BIND");
    CHECK(listen(listener, 1) == 0, "LISTEN");
    puts("ROOT_READY"); fflush(stdout);
    int peer = accept4(listener, NULL, NULL, SOCK_CLOEXEC);
    CHECK(peer >= 0, "ACCEPT");
    close(listener);
    struct ucred cred; socklen_t size = sizeof(cred);
    CHECK(getsockopt(peer, SOL_SOCKET, SO_PEERCRED, &cred, &size) == 0 && size == sizeof(cred) && cred.uid == uid, "PEER_UID");
    char marker = 0;
    struct iovec iov = {.iov_base = &marker, .iov_len = 1};
    union { struct cmsghdr alignment; char buf[CMSG_SPACE(sizeof(int))]; } control;
    struct msghdr message = {.msg_iov = &iov, .msg_iovlen = 1, .msg_control = control.buf, .msg_controllen = sizeof(control.buf)};
    CHECK(recvmsg(peer, &message, MSG_CMSG_CLOEXEC) == 1 && marker == 'T' && !(message.msg_flags & (MSG_TRUNC | MSG_CTRUNC)), "RECEIVE");
    struct cmsghdr *header = CMSG_FIRSTHDR(&message);
    CHECK(header && header->cmsg_level == SOL_SOCKET && header->cmsg_type == SCM_RIGHTS && header->cmsg_len == CMSG_LEN(sizeof(int)), "ONE_FD");
    int fd; memcpy(&fd, CMSG_DATA(header), sizeof(fd));
    struct ifreq ifr = {0};
    CHECK(ioctl(fd, TUNGETIFF, &ifr) == 0 && (ifr.ifr_flags & (IFF_TUN | IFF_NO_PI)) == (IFF_TUN | IFF_NO_PI), "OS_TUN");
    CHECK(send(peer, "A", 1, MSG_NOSIGNAL) == 1, "ACK");
    char tail;
    CHECK(recv(peer, &tail, 1, 0) == 0, "APP_IPC_CLOSE");
    close(peer);
    CHECK(ioctl(fd, TUNGETIFF, &ifr) == 0, "HELD_TUN");
    CHECK(close(fd) == 0, "ROOT_FD_CLOSE");
    puts("ROOT_EXACT_UID_TUN_AND_CLOSE");
    return 0;
}
