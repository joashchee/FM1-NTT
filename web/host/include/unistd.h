/* FM1-NTT web platform: the part of this header the host (host/fm1ntt.c) uses, implemented in web/host/platform.c. MIT. */
#ifndef FM1NTT_WEB_UNISTD_H
#define FM1NTT_WEB_UNISTD_H
#include <sys/types.h>
enum { F_OK = 0, X_OK = 1, W_OK = 2, R_OK = 4 };
enum { STDIN_FILENO, STDOUT_FILENO, STDERR_FILENO };
enum { _SC_NPROCESSORS_ONLN, _SC_CLK_TCK, _SC_PAGESIZE, _SC_PHYS_PAGES, _SC_AVPHYS_PAGES, _SC_NPROCESSORS_CONF };
int access(const char *path, int mode);
int unlink(const char *path);
int rmdir(const char *path);
ssize_t read(int fd, void *p, size_t n);
ssize_t write(int fd, const void *p, size_t n);
int close(int fd);
int fsync(int fd);
int dup2(int a, int b);
ssize_t readlink(const char *restrict path, char *restrict b, size_t n);
pid_t getpid(void);
pid_t fork(void);
int execv(const char *path, char *const argv[]);
int execvp(const char *path, char *const argv[]);
_Noreturn void _exit(int rc);
int usleep(unsigned us);
long sysconf(int name);
int nice(int by);
char *getcwd(char *b, size_t n);
int execl(const char *path, const char *a0, ...);
unsigned geteuid(void);
#endif
