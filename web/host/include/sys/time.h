/* FM1-NTT web platform: the part of this header the host (host/fm1ntt.c) uses, implemented in web/host/platform.c. MIT. */
#ifndef FM1NTT_WEB_SYS_TIME_H
#define FM1NTT_WEB_SYS_TIME_H
#include <time.h>
struct timeval { time_t tv_sec; long tv_usec; };
#endif
