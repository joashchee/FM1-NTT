/* FM1-NTT web platform: the part of this header the host (host/fm1ntt.c) uses, implemented in web/host/platform.c. MIT. */
#ifndef FM1NTT_WEB_STDLIB_H
#define FM1NTT_WEB_STDLIB_H
#include <stddef.h>
void *malloc(size_t n);
void *calloc(size_t n, size_t s);
void *realloc(void *p, size_t n);
void free(void *p);
char *getenv(const char *k);
int setenv(const char *k, const char *v, int over);
int unsetenv(const char *k);
int atoi(const char *s);
long atol(const char *s);
double atof(const char *s);
double strtod(const char *restrict s, char **restrict end);
long strtol(const char *restrict s, char **restrict end, int base);
unsigned long strtoul(const char *restrict s, char **restrict end, int base);
long long strtoll(const char *restrict s, char **restrict end, int base);
unsigned long long strtoull(const char *restrict s, char **restrict end, int base);
void qsort(void *b, size_t n, size_t s, int (*cmp)(const void *, const void *));
static inline int abs(int v) { return v < 0 ? -v : v; }
static inline long labs(long v) { return v < 0 ? -v : v; }
int system(const char *cmd);
char *mkdtemp(char *t);
int atexit(void (*f)(void));
_Noreturn void exit(int rc);
_Noreturn void abort(void);
#define EXIT_SUCCESS 0
#define EXIT_FAILURE 1
int getloadavg(double *l, int n);
#endif
