/* FM1-NTT web platform: the part of this header the host (host/fm1ntt.c) uses, implemented in web/host/platform.c. MIT. */
#ifndef FM1NTT_WEB_SYS_STAT_H
#define FM1NTT_WEB_SYS_STAT_H
#include <sys/types.h>
#include <time.h>
struct stat { mode_t st_mode; unsigned long long st_dev, st_ino; off_t st_size; time_t st_mtime; struct timespec st_mtim; };
#define S_IFDIR 0040000
#define S_IFREG 0100000
#define S_ISDIR(m) (((m) & 0170000) == S_IFDIR)
#define S_ISREG(m) (((m) & 0170000) == S_IFREG)
int stat(const char *restrict path, struct stat *restrict st);
int mkdir(const char *path, mode_t mode);
int chmod(const char *path, mode_t mode);
int mkfifo(const char *path, mode_t mode);
#endif
