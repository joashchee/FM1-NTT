/* FM1-NTT web platform: the part of this header the host (host/fm1ntt.c) uses, implemented in web/host/platform.c. MIT. */
#ifndef FM1NTT_WEB_SYS_STATVFS_H
#define FM1NTT_WEB_SYS_STATVFS_H
struct statvfs { unsigned long f_bsize, f_frsize; unsigned long long f_blocks, f_bfree, f_bavail; unsigned long f_flag; };
int statvfs(const char *restrict path, struct statvfs *restrict sv);
#endif
