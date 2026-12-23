/* FM1-NTT web platform: the part of this header the host (host/fm1ntt.c) uses, implemented in web/host/platform.c. MIT. */
#ifndef FM1NTT_WEB_POLL_H
#define FM1NTT_WEB_POLL_H
struct pollfd { int fd; short events, revents; };
enum { POLLIN = 1, POLLERR = 8, POLLHUP = 16, POLLNVAL = 32 };
typedef unsigned long nfds_t;
int poll(struct pollfd *p, unsigned long n, int ms);
#endif
