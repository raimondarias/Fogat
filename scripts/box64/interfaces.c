/* The addresses of this device. The C library asks the system in a way that
 * Android does not allow to apps, and a Bedrock server without addresses has
 * none to give its players. This asks in the old way, which it does allow. */
#include <errno.h>
#include <ifaddrs.h>
#include <net/if.h>
#include <netinet/in.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/socket.h>
#include <unistd.h>

#define MOST 64

struct one {
    struct ifaddrs is; /* The first: the library gives all back with a free. */
    struct sockaddr_in address, mask, other;
    char name[IFNAMSIZ];
};

int __real_getifaddrs(struct ifaddrs **all);

int __wrap_getifaddrs(struct ifaddrs **all)
{
    if (__real_getifaddrs(all) == 0)
        return 0;
    struct ifreq found[MOST];
    struct ifconf list = {.ifc_len = sizeof found, .ifc_req = found};
    int from = socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0);
    if (from < 0)
        return -1;
    if (ioctl(from, SIOCGIFCONF, &list) != 0) {
        int why = errno;
        close(from);
        errno = why;
        return -1;
    }
    int count = list.ifc_len / (int)sizeof *found;
    struct one *each = count > 0 ? calloc(count, sizeof *each) : NULL;
    *all = NULL;
    for (int i = count - 1; each && i >= 0; i--) {
        struct one *now = &each[i];
        struct ifreq ask = found[i];
        memcpy(now->name, ask.ifr_name, IFNAMSIZ - 1);
        memcpy(&now->address, &ask.ifr_addr, sizeof now->address);
        now->is.ifa_name = now->name;
        now->is.ifa_addr = (struct sockaddr *)&now->address;
        now->is.ifa_flags = IFF_UP | IFF_RUNNING;
        if (ioctl(from, SIOCGIFFLAGS, &ask) == 0)
            now->is.ifa_flags = (unsigned short)ask.ifr_flags;
        ask = found[i];
        if (ioctl(from, SIOCGIFNETMASK, &ask) == 0) {
            memcpy(&now->mask, &ask.ifr_netmask, sizeof now->mask);
        } else {
            now->mask.sin_addr.s_addr = htonl(0xFFFFFF00);
        }
        now->mask.sin_family = AF_INET;
        now->is.ifa_netmask = (struct sockaddr *)&now->mask;
        ask = found[i];
        if (now->is.ifa_flags & IFF_BROADCAST && ioctl(from, SIOCGIFBRDADDR, &ask) == 0) {
            memcpy(&now->other, &ask.ifr_broadaddr, sizeof now->other);
            now->is.ifa_broadaddr = (struct sockaddr *)&now->other;
        }
        now->is.ifa_next = *all;
        *all = &now->is;
    }
    close(from);
    if (count > 0 && !each) {
        errno = ENOMEM;
        return -1;
    }
    return 0;
}
