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
