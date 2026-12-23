/* FM1-NTT web platform: the part of this header the host (host/fm1ntt.c) uses, implemented in web/host/platform.c. MIT. */
#ifndef FM1NTT_WEB_DIRENT_H
#define FM1NTT_WEB_DIRENT_H
typedef struct WebDir DIR;
struct dirent { char d_name[256]; };
DIR *opendir(const char *path);
struct dirent *readdir(DIR *d);
int closedir(DIR *d);
#endif
