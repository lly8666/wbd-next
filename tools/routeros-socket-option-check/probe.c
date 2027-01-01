/* Disposable ordinary UDP socket capability test in an isolated CHR.
 * No added privileges, traffic, packet construction, bind/listen,
 * global sysctl, host config, persistent setting, or application integration.
 */
#define _GNU_SOURCE
#include <errno.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>
#include <linux/capability.h>

static int present_cap_net_admin(void) {
    FILE *f = fopen("/proc/self/status", "r");
    if (!f) return -1;
    char line[512];
    int result = -1;
    while (fgets(line, sizeof line, f)) {
        unsigned long long bits = 0;
        if (sscanf(line, "CapEff: %llx", &bits) == 1) {
            result = (bits & (1ULL << CAP_NET_ADMIN)) != 0;
            break;
        }
    }
    fclose(f);
    return result;
}
static int receive_size(int fd) {
    int size = -1;
    socklen_t n = sizeof(size);
    return getsockopt(fd, SOL_SOCKET, SO_RCVBUF, &size, &n) == 0 ? size : -1;
}
int main(void) {
    int fd = socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0);
    if (fd < 0) {
        printf("ROS_SOCKET_CHECK socket_error=%d %s\n", errno, strerror(errno));
        return 1;
    }
    const int request = 4 * 1024 * 1024;
    int before = receive_size(fd);
    int rc = setsockopt(fd, SOL_SOCKET, SO_RCVBUF, &request, sizeof(request));
    int e = rc < 0 ? errno : 0;
    printf("ROS_SOCKET_CHECK ordinary default=%d request=%d effective=%d errno=%d\n",
        before, request, receive_size(fd), e);
    int cap = present_cap_net_admin();
    printf("ROS_SOCKET_CHECK existing_cap_net_admin=%d\n", cap);
#ifdef SO_RCVBUFFORCE
    if (cap == 1) {
        rc = setsockopt(fd, SOL_SOCKET, SO_RCVBUFFORCE, &request, sizeof(request));
        e = rc < 0 ? errno : 0;
        printf("ROS_SOCKET_CHECK existing_cap_only_force request=%d result=%s effective=%d errno=%d\n",
            request, rc == 0 ? "PASS" : "DENIED", receive_size(fd), e);
    } else {
        puts("ROS_SOCKET_CHECK existing_cap_only_force result=SKIPPED");
    }
#else
    puts("ROS_SOCKET_CHECK existing_cap_only_force result=UNAVAILABLE");
#endif
    close(fd);
    puts("ROS_SOCKET_CHECK_DONE no_traffic=1 no_global_change=1 no_capability_change=1");
    return 0;
}
