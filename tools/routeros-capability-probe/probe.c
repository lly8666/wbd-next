/* Disposable read-only RouterOS kernel capability diagnostic.
 * No packet transmission, interface creation, firewall, route, or kernel change.
 * No listening service or secret.
 */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/utsname.h>
#include <unistd.h>

static void socket_probe(const char *name, int family, int type) {
    int fd = socket(family, type | SOCK_CLOEXEC, 0);
    if (fd < 0) {
        int e = errno;
        printf("ROS_CAP %s FAIL errno=%d %s\n", name, e, strerror(e));
    } else {
        printf("ROS_CAP %s PASS\n", name);
        close(fd);
    }
}
/* Use a disposable ordinary UDP socket only. No bind/listen/send,
 * no privileged buffer options, no global or persistent settings. */
static void receive_buffer_readback(void) {
    FILE *f = fopen("/proc/sys/net/core/rmem_max", "r");
    if (f) {
        unsigned long v = 0;
        if (fscanf(f, "%lu", &v) == 1) printf("ROS_CAP RMEM_MAX_READONLY %lu\n", v);
        else printf("ROS_CAP RMEM_MAX_READONLY UNAVAILABLE\n");
        fclose(f);
    } else {
        printf("ROS_CAP RMEM_MAX_READONLY UNAVAILABLE errno=%d\n", errno);
    }
    int fd = socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0);
    if (fd < 0) {
        printf("ROS_CAP UDP_RCVBUF_SOCKET FAIL errno=%d\n", errno);
        return;
    }
    int before = 0, after = 0, requested = 4 * 1024 * 1024;
    socklen_t n = sizeof(before);
    if (getsockopt(fd, SOL_SOCKET, SO_RCVBUF, &before, &n) != 0) {
        printf("ROS_CAP UDP_RCVBUF_DEFAULT FAIL errno=%d\n", errno);
        close(fd);
        return;
    }
    int rc = setsockopt(fd, SOL_SOCKET, SO_RCVBUF, &requested, sizeof(requested));
    int set_error = rc < 0 ? errno : 0;
    n = sizeof(after);
    if (getsockopt(fd, SOL_SOCKET, SO_RCVBUF, &after, &n) == 0) {
        printf("ROS_CAP UDP_RCVBUF default=%d request=%d effective=%d set_errno=%d\n",
            before, requested, after, set_error);
    } else {
        printf("ROS_CAP UDP_RCVBUF_READBACK FAIL errno=%d\n", errno);
    }
    close(fd);
}

int main(void) {
    struct utsname u;
    if (uname(&u) == 0) {
        printf("ROS_CAP KERNEL %s %s %s\n", u.sysname, u.release, u.machine);
    }
    printf("ROS_CAP CPU_ONLINE %ld\n", sysconf(_SC_NPROCESSORS_ONLN));
    FILE *m = fopen("/proc/meminfo", "r");
    if (m) {
        char s[256];
        while (fgets(s, sizeof s, m)) {
            if (strncmp(s, "MemTotal:", 9) == 0 ||
                strncmp(s, "MemAvailable:", 13) == 0) {
                printf("ROS_CAP %s", s);
            }
        }
        fclose(m);
    }
    socket_probe("TCP_IPV4", AF_INET, SOCK_STREAM);
    socket_probe("UDP_IPV4", AF_INET, SOCK_DGRAM);
    receive_buffer_readback();
    socket_probe("TCP_IPV6", AF_INET6, SOCK_STREAM);
    socket_probe("AF_XDP_SOCKET", AF_XDP, SOCK_RAW);
    int fd = open("/dev/net/tun", O_RDWR | O_CLOEXEC);
    if (fd < 0) {
        int e = errno;
        printf("ROS_CAP TUN_DEVICE_OPEN FAIL errno=%d %s\n", e, strerror(e));
    } else {
        printf("ROS_CAP TUN_DEVICE_OPEN PASS\n");
        close(fd);
    }
    printf("ROS_CAP DONE no_packets_sent=1 no_device_created=1 no_network_config_changed=1\n");
    return 0;
}
