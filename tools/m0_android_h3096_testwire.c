/* Fixture only. Relay IP datagrams between one disposable TUN and stdio. */
#include <errno.h>
#include <fcntl.h>
#include <linux/if.h>
#include <linux/if_tun.h>
#include <poll.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>

static int transfer(int fd, unsigned char *b, size_t size, int out) {
    while (size) {
        ssize_t n = out ? write(fd, b, size) : read(fd, b, size);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) return -1;
        b += n;
        size -= (size_t)n;
    }
    return 0;
}
int main(int argc, char **argv) {
    if (argc != 2 || strncmp(argv[1], "wbdqa", 5) != 0 || strlen(argv[1]) >= IFNAMSIZ) return 2;
    signal(SIGPIPE, SIG_IGN);
    int fd = open("/dev/net/tun", O_RDWR | O_CLOEXEC);
    if (fd < 0) fd = open("/dev/tun", O_RDWR | O_CLOEXEC);
    if (fd < 0) { perror("fixture open TUN"); return 3; }
    struct ifreq ir = {0};
    memcpy(ir.ifr_name, argv[1], strlen(argv[1]) + 1);
    ir.ifr_flags = IFF_TUN | IFF_NO_PI;
    if (ioctl(fd, TUNSETIFF, &ir)) { perror("fixture TUNSETIFF"); return 4; }
    unsigned char hello[] = "WBDTUN\n";
    if (transfer(STDOUT_FILENO, hello, sizeof(hello)-1, 1)) return 5;
    struct pollfd p[2]={{.fd=STDIN_FILENO,.events=POLLIN},{.fd=fd,.events=POLLIN}};
    unsigned char buffer[65537];
    for (;;) {
        int n = poll(p, 2, -1);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) return 6;
        if (p[0].revents & POLLIN) {
            if (transfer(STDIN_FILENO, buffer, 2, 0)) return 0;
            size_t size=((size_t)buffer[0] << 8) | buffer[1];
            if (size==0 || transfer(STDIN_FILENO, buffer, size, 0)) return 7;
            ssize_t wrote;
            do { wrote = write(fd, buffer, size); } while (wrote < 0 && errno == EINTR);
            if (wrote < 0 && (errno == EIO || errno == ENETDOWN)) continue;
            if (wrote != (ssize_t)size) { perror("fixture writes TUN"); return 8; }
        } else if (p[0].revents & (POLLERR | POLLHUP | POLLNVAL)) return 0;
        if (p[1].revents & POLLIN) {
            ssize_t got=read(fd, buffer+2, sizeof(buffer)-2);
            if (got <= 0) return 9;
            buffer[0]=(unsigned char)((size_t)got>>8);
            buffer[1]=(unsigned char)got;
            if (transfer(STDOUT_FILENO,buffer,(size_t)got+2,1)) return 0;
        }
    }
}
