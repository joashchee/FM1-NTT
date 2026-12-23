/* FM1-NTT web platform: the part of this header the host (host/fm1ntt.c) uses, implemented in web/host/platform.c. MIT. */
#ifndef FM1NTT_WEB_TIME_H
#define FM1NTT_WEB_TIME_H
#include <stddef.h>
typedef long long time_t;
struct timespec { time_t tv_sec; long tv_nsec; };
struct tm { int tm_sec, tm_min, tm_hour, tm_mday, tm_mon, tm_year, tm_wday, tm_yday, tm_isdst; };
enum { CLOCK_REALTIME, CLOCK_MONOTONIC };
time_t time(time_t *t);
int clock_gettime(int id, struct timespec *t);
struct tm *localtime(const time_t *t);
struct tm *localtime_r(const time_t *t, struct tm *out);
struct tm *gmtime(const time_t *t);
size_t strftime(char *restrict s, size_t n, const char *restrict fmt, const struct tm *restrict t);
int nanosleep(const struct timespec *t, struct timespec *left);
#endif
