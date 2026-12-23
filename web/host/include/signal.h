/* FM1-NTT web platform: the part of this header the host (host/fm1ntt.c) uses, implemented in web/host/platform.c. MIT. */
#ifndef FM1NTT_WEB_SIGNAL_H
#define FM1NTT_WEB_SIGNAL_H
#include <sys/types.h>
typedef int sig_atomic_t;
typedef struct { int unused; } sigset_t;
struct sigaction { void (*sa_handler)(int); sigset_t sa_mask; int sa_flags; };
enum { SIGINT = 2, SIGKILL = 9, SIGTERM = 15, SIGCONT = 18, SIGSTOP = 19 };
#define SIG_DFL ((void (*)(int))0)
#define SIG_IGN ((void (*)(int))1)
void (*signal(int s, void (*h)(int)))(int);
int sigaction(int s, const struct sigaction *restrict a, struct sigaction *restrict o);
int sigemptyset(sigset_t *s);
int kill(pid_t pid, int sig);
#endif
