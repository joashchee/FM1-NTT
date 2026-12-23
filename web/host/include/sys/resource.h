/* FM1-NTT web platform: the part of this header the host (host/fm1ntt.c) uses, implemented in web/host/platform.c. MIT. */
#ifndef FM1NTT_WEB_SYS_RESOURCE_H
#define FM1NTT_WEB_SYS_RESOURCE_H
#include <sys/time.h>
struct rusage { struct timeval ru_utime, ru_stime; long ru_maxrss, ru_nvcsw, ru_nivcsw; };
enum { RUSAGE_SELF = 0, PRIO_PROCESS = 0 };
int getrusage(int who, struct rusage *r);
int setpriority(int which, int who, int prio);
#endif
