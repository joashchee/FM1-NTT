/* FM1-NTT web platform: the part of this header the host (host/fm1ntt.c) uses, implemented in web/host/platform.c. MIT. */
#ifndef FM1NTT_WEB_SYS_WAIT_H
#define FM1NTT_WEB_SYS_WAIT_H
#include <sys/types.h>
enum { WNOHANG = 1, WUNTRACED = 2 };
#define WIFEXITED(s) 1
#define WEXITSTATUS(s) (s)
#define WIFSIGNALED(s) 0
#define WIFSTOPPED(s) 0
#define WTERMSIG(s) 0
pid_t waitpid(pid_t pid, int *st, int opt);
#endif
