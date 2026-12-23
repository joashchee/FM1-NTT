/* FM1-NTT web platform: what the host (host/fm1ntt.c) expects of a computer, for one Web Worker. MIT.
 *
 *   files     an in-memory tree of paths. A file under the app's folder is told to the page when it is finished (web_saved, web_gone), which keeps it in the
 *             browser's storage and puts it back at the next start (web_fs_put). A file that ships with the app is a stub (web_fs_stub) until it is opened: then
 *             the page is asked for its bytes (web_need).
 *   threads   there are none: SDL_CreateThread keeps the function, and platform_threads runs it to its end after the frame that shows its progress box. While it
 *             runs, the clock calls it makes let the box move four times a second.
 *   sound     the callback runs when the page asks for a buffer (web/host/web.c).
 *   the rest  no processes, no devices, no signals: each says so in the way the host already handles on a computer without them (fork fails, popen is NULL).
 * Every size is bounded: files, a file's bytes, open handles, events. The headers are web/host/include. */
#include <SDL.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/statvfs.h>
#include <sys/utsname.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
#include "platform.h"
#include "text.h"

#define IMPORT(name) __attribute__((import_module("env"), import_name(#name))) extern
IMPORT(web_now) double web_now(void);                               /* milliseconds, monotonic */
IMPORT(web_time) double web_time(void);                             /* seconds since 1970 */
IMPORT(web_tz) int web_tz(double t);                                /* minutes east of UTC at that time */
IMPORT(web_sleep) void web_sleep(int ms);
IMPORT(web_cancel) int web_cancel(void);                             /* 1 once after Escape was pressed while a turn is taking long */
IMPORT(web_present) void web_present(const uint8_t *rgba, int w, int h);
IMPORT(web_log) void web_log(const char *s, int n, int err);
IMPORT(web_saved) void web_saved(const char *path);                 /* the file is finished: read it back with web_fs_size and web_fs_read */
IMPORT(web_gone) void web_gone(const char *path);
IMPORT(web_need) int web_need(const char *path);                    /* call web_fs_put with this file's bytes now; 1 when done */

int errno;

/* ---- memory: the Rust allocator's blocks with their length in front ------------------------------------------------------------------------------------- */
extern void *fm1ntt_wasm_alloc(size_t n);                           /* zeroed; NULL over 64 MiB */
extern void fm1ntt_wasm_free(void *p, size_t n);
void *malloc(size_t n) {
    if (n > (64u << 20) - 16) { errno = ENOMEM; return NULL; }
    size_t *p = fm1ntt_wasm_alloc(n + 16 + 8);                      /* the block may be only byte-aligned: move up to 8, and keep the start and the length */
    if (!p) { errno = ENOMEM; return NULL; }
    uintptr_t raw = (uintptr_t)p, at = (raw + 16 + 7) & ~(uintptr_t)7;
    ((size_t *)at)[-1] = n; ((uintptr_t *)at)[-2] = raw;
    return (void *)at;
}
void free(void *p) { if (p) fm1ntt_wasm_free((void *)((uintptr_t *)p)[-2], ((size_t *)p)[-1] + 24); }
void *calloc(size_t n, size_t s) { return s && n > (size_t)-1 / s ? NULL : malloc(n * s); }
void *realloc(void *p, size_t n) {
    void *q = malloc(n);
    if (p && q) { size_t o = ((size_t *)p)[-1]; memcpy(q, p, o < n ? o : n); free(p); }
    return q;
}

/* ---- strings --------------------------------------------------------------------------------------------------------------------------------------------- */
static int lc(int c) { return c >= 'A' && c <= 'Z' ? c + 32 : c; }
void *memchr(const void *s, int c, size_t n) { const unsigned char *p = s; for (; n--; p++) if (*p == (unsigned char)c) return (void *)p; return NULL; }
size_t strlen(const char *s) { const char *p = s; while (*p) p++; return (size_t)(p - s); }
size_t strnlen(const char *s, size_t n) { size_t k = 0; while (k < n && s[k]) k++; return k; }
int strncmp(const char *a, const char *b, size_t n) { for (; n; n--, a++, b++) { if (*a != *b) return (unsigned char)*a - (unsigned char)*b; if (!*a) break; } return 0; }
int strcmp(const char *a, const char *b) { return strncmp(a, b, (size_t)-1); }
int strncasecmp(const char *a, const char *b, size_t n) { for (; n; n--, a++, b++) { int x = lc((unsigned char)*a), y = lc((unsigned char)*b); if (x != y) return x - y; if (!x) break; } return 0; }
int strcasecmp(const char *a, const char *b) { return strncasecmp(a, b, (size_t)-1); }
char *strcpy(char *restrict d, const char *restrict s) { memcpy(d, s, strlen(s) + 1); return d; }
char *strncpy(char *restrict d, const char *restrict s, size_t n) { size_t k = strnlen(s, n); memcpy(d, s, k); memset(d + k, 0, n - k); return d; }
char *strcat(char *restrict d, const char *restrict s) { strcpy(d + strlen(d), s); return d; }
char *strncat(char *restrict d, const char *restrict s, size_t n) { size_t l = strlen(d), k = strnlen(s, n); memcpy(d + l, s, k); d[l + k] = 0; return d; }
char *strchr(const char *s, int c) { for (;; s++) { if (*s == (char)c) return (char *)s; if (!*s) return NULL; } }
char *strrchr(const char *s, int c) { const char *r = NULL; for (;; s++) { if (*s == (char)c) r = s; if (!*s) return (char *)r; } }
char *strstr(const char *h, const char *n) { size_t k = strlen(n); for (;; h++) { if (!strncmp(h, n, k)) return (char *)h; if (!*h) return NULL; } }
char *strcasestr(const char *h, const char *n) { size_t k = strlen(n); for (;; h++) { if (!strncasecmp(h, n, k)) return (char *)h; if (!*h) return NULL; } }
size_t strspn(const char *s, const char *set) { size_t n = 0; while (s[n] && strchr(set, s[n])) n++; return n; }
size_t strcspn(const char *s, const char *set) { size_t n = 0; while (s[n] && !strchr(set, s[n])) n++; return n; }
char *strpbrk(const char *s, const char *set) { s += strcspn(s, set); return *s ? (char *)s : NULL; }
char *strtok_r(char *restrict s, const char *restrict d, char **restrict save) {
    if (!s) s = *save;
    s += strspn(s, d);
    if (!*s) { *save = s; return NULL; }
    char *e = s + strcspn(s, d);
    *save = *e ? e + 1 : e;
    *e = 0;
    return s;
}
char *strtok(char *restrict s, const char *restrict d) { static char *save; return strtok_r(s, d, &save); }
char *strdup(const char *s) { size_t n = strlen(s) + 1; char *p = malloc(n); if (p) memcpy(p, s, n); return p; }
char *strerror(int e) { return e == ENOENT ? "No such file" : e == ENOSPC ? "No space left" : e == ENOMEM ? "Out of memory" : e == ENOSYS ? "Not in a browser" : e == EIO ? "It could not be fetched" : "Error"; }

/* ---- numbers and text --------------------------------------------------------------------------------------------------------------------------------------- */
int vsnprintf(char *restrict b, size_t n, const char *restrict f, va_list ap) { return wt_vsnprintf(b, n, f, ap); }
int snprintf(char *restrict b, size_t n, const char *restrict f, ...) { va_list ap; va_start(ap, f); int r = wt_vsnprintf(b, n, f, ap); va_end(ap); return r; }
unsigned long long strtoull(const char *restrict s, char **restrict end, int base) { int neg; unsigned long long v = wt_strtoull(s, end, base, &neg); return neg ? 0 - v : v; }
long long strtoll(const char *restrict s, char **restrict end, int base) {
    int neg; unsigned long long v = wt_strtoull(s, end, base, &neg);
    if (v > 0x7fffffffffffffffULL) return neg ? -0x7fffffffffffffffLL - 1 : 0x7fffffffffffffffLL;
    return neg ? -(long long)v : (long long)v;
}
unsigned long strtoul(const char *restrict s, char **restrict end, int base) { int neg; unsigned long long v = wt_strtoull(s, end, base, &neg); unsigned long r = v > 0xffffffffu ? 0xffffffffu : (unsigned long)v; return neg ? 0 - r : r; }
long strtol(const char *restrict s, char **restrict end, int base) { long long v = strtoll(s, end, base); return v > 0x7fffffff ? 0x7fffffff : v < -0x7fffffff - 1 ? -0x7fffffff - 1 : (long)v; }
int atoi(const char *s) { return (int)strtol(s, NULL, 10); }
long atol(const char *s) { return strtol(s, NULL, 10); }
double strtod(const char *restrict s, char **restrict end) { return wt_strtod(s, end); }
double atof(const char *s) { return wt_strtod(s, NULL); }
/* insertion sort: the host sorts a list of files or processes, 192 at most, nearly in order already */
void qsort(void *base, size_t n, size_t s, int (*cmp)(const void *, const void *)) {
    char *b = base, *t = malloc(s ? s : 1);
    if (!t) return;
    for (size_t i = 1; i < n; i++) {
        size_t j = i;
        memcpy(t, b + i * s, s);
        for (; j > 0 && cmp(b + (j - 1) * s, t) > 0; j--) memcpy(b + j * s, b + (j - 1) * s, s);
        memcpy(b + j * s, t, s);
    }
    free(t);
}
/* scanf for what the host scans: %d %i %u %llu %s %c with a width, %n, %*, a [^...] set, blanks and literal characters */
static int scan(const char *s, const char *f, va_list ap, int *used) {
    const char *p = s;
    int got = 0;
    for (; *f; f++) {
        if (*f == ' ' || *f == '\n' || *f == '\t') { while (*p == ' ' || (*p >= 9 && *p <= 13)) p++; continue; }
        if (*f != '%') { if (*p != *f) goto out; p++; continue; }
        f++;
        int skip = 0, width = 0, lng = 0;
        if (*f == '*') { skip = 1; f++; }
        while (*f >= '0' && *f <= '9') width = width * 10 + *f++ - '0';
        while (*f == 'l') { lng++; f++; }
        if (*f == 'n') { *va_arg(ap, int *) = (int)(p - s); continue; }
        if (*f != 'c' && *f != '[') while (*p == ' ' || (*p >= 9 && *p <= 13)) p++;
        if (!*p) { if (!got) got = -1; goto out; }
        if (*f == 'c') { if (!skip) { *va_arg(ap, char *) = *p; got++; } p++; continue; }
        if (*f == 's' || *f == '[') {
            char set[32] = " \t\r\n\v\f";
            int inv = 1, k = 0;
            if (*f == '[') {
                size_t n = 0;
                f++;
                inv = *f == '^';
                if (inv) f++;
                while (*f && (*f != ']' || !n)) { if (n < sizeof set - 1) set[n++] = *f; f++; }
                set[n] = 0;
            }
            char *o = skip ? NULL : va_arg(ap, char *);
            while (*p && (strchr(set, *p) != NULL) != inv && (!width || k < width)) { if (o) o[k] = *p; k++; p++; }
            if (!k) goto out;
            if (o) { o[k] = 0; got++; }
            continue;
        }
        char *e;
        long long v = *f == 'u' ? (long long)strtoull(p, &e, 10) : strtoll(p, &e, *f == 'x' ? 16 : 10);
        if (e == p) goto out;
        p = e;
        if (skip) continue;
        if (lng >= 2) *va_arg(ap, long long *) = v; else if (lng) *va_arg(ap, long *) = (long)v; else *va_arg(ap, int *) = (int)v;
        got++;
    }
out:
    if (used) *used = (int)(p - s);
    return got;
}
int sscanf(const char *restrict s, const char *restrict f, ...) { va_list ap; va_start(ap, f); int r = scan(s, f, ap, NULL); va_end(ap); return r; }

/* ---- the environment and the system -------------------------------------------------------------------------------------------------------------------------- */
enum { ENVS = 48 };
static struct { char k[40], *v; } g_env[ENVS];
char *getenv(const char *k) { for (int i = 0; i < ENVS; i++) if (g_env[i].v && !strcmp(g_env[i].k, k)) return g_env[i].v; return NULL; }
int unsetenv(const char *k) { for (int i = 0; i < ENVS; i++) if (g_env[i].v && !strcmp(g_env[i].k, k)) { free(g_env[i].v); g_env[i].v = NULL; } return 0; }
int setenv(const char *k, const char *v, int over) {
    if (getenv(k)) { if (!over) return 0; unsetenv(k); }
    for (int i = 0; i < ENVS; i++) if (!g_env[i].v) { snprintf(g_env[i].k, sizeof g_env[i].k, "%s", k); g_env[i].v = strdup(v); return g_env[i].v ? 0 : -1; }
    errno = ENOMEM;
    return -1;
}
int uname(struct utsname *u) {
    memset(u, 0, sizeof *u);
    snprintf(u->sysname, sizeof u->sysname, "Web");
    snprintf(u->machine, sizeof u->machine, "wasm32");
    const char *b = getenv("WEB_BROWSER");
    snprintf(u->release, sizeof u->release, "%s", b ? b : "a browser");
    return 0;
}
long sysconf(int n) { const char *c = getenv("WEB_CORES"); return n == _SC_PAGESIZE ? 65536 : n == _SC_CLK_TCK ? 100 : n == _SC_NPROCESSORS_ONLN || n == _SC_NPROCESSORS_CONF ? (c && atoi(c) > 0 ? atoi(c) : 1) : -1; }
int getloadavg(double *l, int n) { (void)l; (void)n; return -1; }
int getrusage(int who, struct rusage *r) { (void)who; memset(r, 0, sizeof *r); return -1; }
int setpriority(int a, int b, int c) { (void)a; (void)b; (void)c; return -1; }
int nice(int b) { (void)b; return -1; }
static int nosys(void) { errno = ENOSYS; return -1; }
pid_t fork(void) { return nosys(); }
int execv(const char *p, char *const a[]) { (void)p; (void)a; return nosys(); }
int execvp(const char *p, char *const a[]) { (void)p; (void)a; return nosys(); }
int execl(const char *p, const char *a, ...) { (void)p; (void)a; return nosys(); }
pid_t waitpid(pid_t p, int *st, int o) { (void)p; (void)st; (void)o; errno = ECHILD; return -1; }
int kill(pid_t p, int s) { (void)p; (void)s; errno = ESRCH; return -1; }
pid_t getpid(void) { return 1; }
unsigned geteuid(void) { return 1000; }
FILE *popen(const char *c, const char *m) { (void)c; (void)m; errno = ENOSYS; return NULL; }
int pclose(FILE *f) { return fclose(f); }
void (*signal(int s, void (*h)(int)))(int) { (void)s; (void)h; return SIG_DFL; }
int sigaction(int s, const struct sigaction *restrict a, struct sigaction *restrict o) { (void)s; (void)a; if (o) memset(o, 0, sizeof *o); return 0; }
int sigemptyset(sigset_t *s) { s->unused = 0; return 0; }
int poll(struct pollfd *p, nfds_t n, int ms) { (void)p; (void)n; (void)ms; return 0; }
int atexit(void (*f)(void)) { (void)f; return 0; }              /* a page has no exit: app_close does what matters */
_Noreturn void exit(int rc) { (void)rc; __builtin_trap(); }
_Noreturn void _exit(int rc) { (void)rc; __builtin_trap(); }
_Noreturn void abort(void) { __builtin_trap(); }

/* ---- time ------------------------------------------------------------------------------------------------------------------------------------------------- */
static void thread_tick(void);
time_t time(time_t *t) { time_t v = (time_t)web_time(); if (t) *t = v; return v; }
int clock_gettime(int id, struct timespec *t) {
    double s = id == CLOCK_REALTIME ? web_time() : web_now() / 1000.0;
    t->tv_sec = (time_t)s; t->tv_nsec = (long)((s - (double)t->tv_sec) * 1e9);
    thread_tick();
    return 0;
}
struct tm *gmtime(const time_t *tp) {
    static struct tm r;
    long long t = *tp, d = t / 86400, s = t % 86400;
    if (s < 0) { s += 86400; d--; }
    memset(&r, 0, sizeof r);
    r.tm_hour = (int)(s / 3600); r.tm_min = (int)(s / 60 % 60); r.tm_sec = (int)(s % 60);
    r.tm_wday = (int)(((d + 4) % 7 + 7) % 7);
    d += 719468;                                                    /* days since 0000-03-01: the civil calendar in 400-year eras */
    long long era = (d >= 0 ? d : d - 146096) / 146097;
    int doe = (int)(d - era * 146097), yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365, doy = doe - (365 * yoe + yoe / 4 - yoe / 100), mp = (5 * doy + 2) / 153;
    r.tm_mday = doy - (153 * mp + 2) / 5 + 1;
    r.tm_mon = mp < 10 ? mp + 2 : mp - 10;
    r.tm_year = (int)(yoe + era * 400 + (r.tm_mon <= 1)) - 1900;
    return &r;
}
struct tm *localtime(const time_t *t) { time_t l = *t + web_tz((double)*t) * 60LL; return gmtime(&l); }
struct tm *localtime_r(const time_t *t, struct tm *o) { *o = *localtime(t); return o; }
size_t strftime(char *restrict s, size_t n, const char *restrict f, const struct tm *restrict t) {
    size_t k = 0;
    for (; *f; f++) {
        char b[8];
        if (*f != '%') snprintf(b, sizeof b, "%c", *f);
        else switch (*++f) {
        case 'Y': snprintf(b, sizeof b, "%04d", t->tm_year + 1900); break;
        case 'm': snprintf(b, sizeof b, "%02d", t->tm_mon + 1); break;
        case 'd': snprintf(b, sizeof b, "%02d", t->tm_mday); break;
        case 'H': snprintf(b, sizeof b, "%02d", t->tm_hour); break;
        case 'M': snprintf(b, sizeof b, "%02d", t->tm_min); break;
        case 'S': snprintf(b, sizeof b, "%02d", t->tm_sec); break;
        default: b[0] = 0; break;
        }
        size_t l = strlen(b);
        if (k + l >= n) return 0;
        memcpy(s + k, b, l); k += l;
    }
    if (n) s[k] = 0;
    return k;
}
static double g_t0 = -1;
Uint32 SDL_GetTicks(void) { double t = web_now(); if (g_t0 < 0) g_t0 = t - 1; thread_tick(); return (Uint32)(uint64_t)(t - g_t0); }
Uint64 SDL_GetPerformanceCounter(void) { thread_tick(); return (Uint64)(web_now() * 1000.0); }
void SDL_Delay(Uint32 ms) { thread_tick(); web_sleep((int)ms); thread_tick(); }
int usleep(unsigned us) { SDL_Delay(us / 1000); return 0; }
int nanosleep(const struct timespec *t, struct timespec *l) { (void)l; SDL_Delay((Uint32)(t->tv_sec * 1000 + t->tv_nsec / 1000000)); return 0; }

/* ---- files -------------------------------------------------------------------------------------------------------------------------------------------------- */
enum { NODES = 600, PAGE = 1 << 18, PAGES = 1024, HANDLES = 32, PATH = 320 };        /* 600 files and folders, 256 MiB a file at most */
typedef struct { char path[PATH]; uint8_t **pg; size_t size; time_t mtime; int used, dir, stub, refs, dead; } Node;
struct WebFile { Node *n; size_t pos; int used, wr, app, eof, err, touched, std; char line[256]; int ln; };
struct WebDir { char path[PATH]; int at; struct dirent e; };
static Node g_nodes[NODES];
static FILE g_files[HANDLES], g_std[2] = {{.used = 1, .wr = 1, .std = 1}, {.used = 1, .wr = 1, .std = 2}};
FILE *const stdout = &g_std[0], *const stderr = &g_std[1];
static char g_keep[PATH];                                           /* the folder the page keeps */
static uint64_t g_space_total = 1ULL << 30, g_space_free = 1ULL << 30;

/* An absolute path with no "//", "." or ".."; 0 when it does not fit. */
static int clean(const char *in, char *out) {
    size_t n = 0;
    while (*in) {
        while (*in == '/') in++;
        size_t k = strcspn(in, "/");
        if (!k) break;
        if (k == 1 && in[0] == '.') {}
        else if (k == 2 && in[0] == '.' && in[1] == '.') { while (n && out[--n] != '/') {} }
        else { if (n + k + 2 > PATH) { errno = ENAMETOOLONG; return 0; } out[n++] = '/'; memcpy(out + n, in, k); n += k; }
        in += k;
    }
    if (!n) out[n++] = '/';
    out[n] = 0;
    return 1;
}
static Node *find(const char *p) { for (int i = 0; i < NODES; i++) if (g_nodes[i].used && !g_nodes[i].dead && !strcmp(g_nodes[i].path, p)) return &g_nodes[i]; return NULL; }
static int is_root(const char *p) { return p[0] == '/' && !p[1]; }
static int parent_ok(const char *p) {
    char d[PATH];
    snprintf(d, sizeof d, "%s", p);
    char *s = strrchr(d, '/');
    if (s == d) return 1;
    *s = 0;
    Node *n = find(d);
    if (!n || !n->dir) { errno = n ? ENOTDIR : ENOENT; return 0; }
    return 1;
}
static Node *add(const char *p, int dir) {
    for (int i = 0; i < NODES; i++) if (!g_nodes[i].used) {
        Node *n = &g_nodes[i];
        memset(n, 0, sizeof *n);
        snprintf(n->path, sizeof n->path, "%s", p);
        n->used = 1; n->dir = dir; n->mtime = time(NULL);
        return n;
    }
    errno = ENOSPC;
    return NULL;
}
static void truncate_node(Node *n) { if (n->pg) { for (int i = 0; i < PAGES; i++) free(n->pg[i]); free(n->pg); n->pg = NULL; } n->size = 0; n->stub = 0; }
static void drop(Node *n) { if (n->refs) { n->dead = 1; return; } truncate_node(n); n->used = 0; }
static int kept(const char *p) { size_t k = strlen(g_keep); return k && !strncmp(p, g_keep, k) && p[k] == '/' && !(strlen(p) > 5 && !strcmp(p + strlen(p) - 5, ".part")) && !strstr(p, "/Demo/.work"); }
static size_t node_read(const Node *n, size_t at, void *out, size_t len) {
    size_t k = 0;
    if (at >= n->size) return 0;
    if (len > n->size - at) len = n->size - at;
    while (k < len) {
        size_t o = (at + k) % PAGE, m = PAGE - o < len - k ? PAGE - o : len - k;
        const uint8_t *pg = n->pg ? n->pg[(at + k) / PAGE] : NULL;
        if (pg) memcpy((char *)out + k, pg + o, m); else memset((char *)out + k, 0, m);
        k += m;
    }
    return k;
}
static size_t node_write(Node *n, size_t at, const void *in, size_t len) {
    size_t k = 0;
    if (!n->pg && !(n->pg = calloc(PAGES, sizeof *n->pg))) return 0;
    while (k < len) {
        size_t i = (at + k) / PAGE, o = (at + k) % PAGE, m = PAGE - o < len - k ? PAGE - o : len - k;
        if (i >= PAGES || (!n->pg[i] && !(n->pg[i] = malloc(PAGE)))) { errno = ENOSPC; break; }     /* malloc's blocks are zeroed */
        memcpy(n->pg[i] + o, (const char *)in + k, m);
        k += m;
    }
    if (at + k > n->size) n->size = at + k;
    return k;
}
static int fetched(Node *n) { if (n->stub) web_need(n->path); if (n->stub) { errno = EIO; return 0; } return 1; }

FILE *fopen(const char *restrict path, const char *restrict mode) {
    char p[PATH];
    if (!clean(path, p)) return NULL;
    int wr = mode[0] != 'r' || strchr(mode, '+') != NULL;
    Node *n = find(p);
    if (n && n->dir) { errno = EISDIR; return NULL; }
    FILE *f = NULL;
    for (int i = 0; i < HANDLES && !f; i++) if (!g_files[i].used) f = &g_files[i];
    if (!f) { errno = ENOMEM; return NULL; }
    if (mode[0] == 'r') { if (!n) { errno = ENOENT; return NULL; } if (!fetched(n)) return NULL; }
    else if (!n) { if (!parent_ok(p) || !(n = add(p, 0))) return NULL; }
    else if (mode[0] == 'w') truncate_node(n);
    memset(f, 0, sizeof *f);
    f->used = 1; f->n = n; f->wr = wr; f->app = mode[0] == 'a'; f->touched = mode[0] != 'r';
    n->refs++;
    return f;
}
static void std_flush(FILE *f) { if (f->ln) web_log(f->line, f->ln, f->std == 2); f->ln = 0; }
int fclose(FILE *f) {
    if (f->std) return 0;
    Node *n = f->n;
    f->used = 0;
    n->refs--;
    if (n->dead) drop(n);
    else if (f->touched) { n->mtime = time(NULL); if (kept(n->path)) web_saved(n->path); }
    return f->err ? EOF : 0;
}
size_t fread(void *restrict p, size_t s, size_t n, FILE *restrict f) {
    if (f->std || !s || !n) return 0;
    size_t want = s * n, got = node_read(f->n, f->pos, p, want);
    f->pos += got;
    if (got < want) f->eof = 1;
    return got / s;
}
size_t fwrite(const void *restrict p, size_t s, size_t n, FILE *restrict f) {
    const char *c = p;
    if (f->std) { for (size_t i = 0; i < s * n; i++) { if (c[i] == '\n' || f->ln == (int)sizeof f->line) std_flush(f); if (c[i] != '\n') f->line[f->ln++] = c[i]; } return n; }
    if (!f->wr || !s || !n) return 0;
    if (f->app) f->pos = f->n->size;
    size_t did = node_write(f->n, f->pos, p, s * n);
    f->pos += did; f->touched = 1;
    if (did < s * n) f->err = 1;
    return did / s;
}
int fseek(FILE *f, long off, int wh) {
    if (f->std) return -1;
    long long to = off + (wh == SEEK_CUR ? (long long)f->pos : wh == SEEK_END ? (long long)f->n->size : 0);
    if (to < 0) { errno = EINVAL; return -1; }
    f->pos = (size_t)to; f->eof = 0;
    return 0;
}
long ftell(FILE *f) { return f->std ? -1 : (long)f->pos; }
void rewind(FILE *f) { fseek(f, 0, SEEK_SET); f->err = 0; }
int fflush(FILE *f) { if (f && f->std) std_flush(f); return f && f->err ? EOF : 0; }
int feof(FILE *f) { return f->eof; }
int ferror(FILE *f) { return f->err; }
int fgetc(FILE *f) { unsigned char c; return fread(&c, 1, 1, f) == 1 ? c : EOF; }
char *fgets(char *restrict s, int n, FILE *restrict f) {
    int k = 0;
    while (k < n - 1) { int c = fgetc(f); if (c == EOF) break; s[k++] = (char)c; if (c == '\n') break; }
    if (!k) return NULL;
    s[k] = 0;
    return s;
}
int fputs(const char *restrict s, FILE *restrict f) { size_t n = strlen(s); return fwrite(s, 1, n, f) == n ? 0 : EOF; }
int fputc(int c, FILE *f) { char b = (char)c; return fwrite(&b, 1, 1, f) == 1 ? c : EOF; }
int puts(const char *s) { fputs(s, stdout); return fputc('\n', stdout); }
int setvbuf(FILE *f, char *b, int m, size_t n) { (void)f; (void)b; (void)m; (void)n; return 0; }
void perror(const char *s) { fprintf(stderr, "%s: %s\n", s, strerror(errno)); }
int vfprintf(FILE *restrict f, const char *restrict fm, va_list ap) {
    char b[1024], *p = b;
    va_list again;
    va_copy(again, ap);
    int n = wt_vsnprintf(b, sizeof b, fm, ap);
    if (n >= (int)sizeof b && (p = malloc((size_t)n + 1))) wt_vsnprintf(p, (size_t)n + 1, fm, again);
    va_end(again);
    if (!p) return -1;
    int ok = fwrite(p, 1, (size_t)n, f) == (size_t)n;
    if (p != b) free(p);
    return ok ? n : -1;
}
int fprintf(FILE *restrict f, const char *restrict fm, ...) { va_list ap; va_start(ap, fm); int n = vfprintf(f, fm, ap); va_end(ap); return n; }
int printf(const char *restrict fm, ...) { va_list ap; va_start(ap, fm); int n = vfprintf(stdout, fm, ap); va_end(ap); return n; }
int fscanf(FILE *restrict f, const char *restrict fm, ...) {        /* a line at a time, which is how the host uses it */
    char b[4600];
    if (!fgets(b, sizeof b, f)) return EOF;
    va_list ap; va_start(ap, fm); int r = scan(b, fm, ap, NULL); va_end(ap);
    return r;
}
/* file descriptors: a handle's number plus 3 */
int fileno(FILE *f) { return f->std ? f->std : (int)(f - g_files) + 3; }
static FILE *of_fd(int fd) { return fd == 1 ? stdout : fd == 2 ? stderr : fd >= 3 && fd < 3 + HANDLES && g_files[fd - 3].used ? &g_files[fd - 3] : NULL; }
int open(const char *path, int fl, ...) {
    char p[PATH];
    int acc = fl & 3;
    if (!clean(path, p)) return -1;
    Node *n = find(p);
    if (!n && !(fl & O_CREAT)) { errno = ENOENT; return -1; }
    if (n && (fl & O_CREAT) && (fl & O_EXCL)) { errno = EEXIST; return -1; }
    FILE *f = fopen(p, acc == O_RDONLY ? "r" : !n || (fl & O_TRUNC) ? "w+" : "r+");
    return f ? fileno(f) : -1;
}
ssize_t read(int fd, void *p, size_t n) { FILE *f = of_fd(fd); if (!f) { errno = EBADF; return -1; } return (ssize_t)fread(p, 1, n, f); }
ssize_t write(int fd, const void *p, size_t n) { FILE *f = of_fd(fd); if (!f) { errno = EBADF; return -1; } size_t k = fwrite(p, 1, n, f); return k || !n ? (ssize_t)k : -1; }
int close(int fd) { FILE *f = of_fd(fd); if (!f) { errno = EBADF; return -1; } return fclose(f); }
int fsync(int fd) { return of_fd(fd) ? 0 : -1; }
int dup2(int a, int b) { (void)a; (void)b; return nosys(); }

int stat(const char *restrict path, struct stat *restrict st) {
    char p[PATH];
    if (!clean(path, p)) return -1;
    Node *n = find(p);
    memset(st, 0, sizeof *st);
    if (!n && !is_root(p)) { errno = ENOENT; return -1; }
    st->st_mode = !n || n->dir ? S_IFDIR | 0755 : S_IFREG | 0644;
    st->st_dev = 1; st->st_ino = n ? (unsigned long long)(n - g_nodes) + 2 : 1;
    if (n) { st->st_size = (off_t)n->size; st->st_mtime = n->mtime; st->st_mtim.tv_sec = n->mtime; }
    return 0;
}
int access(const char *path, int mode) { struct stat st; (void)mode; return stat(path, &st); }
int mkdir(const char *path, mode_t m) {
    char p[PATH];
    (void)m;
    if (!clean(path, p)) return -1;
    if (is_root(p) || find(p)) { errno = EEXIST; return -1; }
    return parent_ok(p) && add(p, 1) ? 0 : -1;
}
int mkfifo(const char *p, mode_t m) { (void)p; (void)m; return nosys(); }
int chmod(const char *p, mode_t m) { (void)p; (void)m; return 0; }
int unlink(const char *path) {
    char p[PATH];
    if (!clean(path, p)) return -1;
    Node *n = find(p);
    if (!n || n->dir) { errno = n ? EISDIR : ENOENT; return -1; }
    drop(n);
    if (kept(p)) web_gone(p);
    return 0;
}
static int below(const char *p, const char *dir) { size_t k = strlen(dir); return !strncmp(p, dir, k) && p[k] == '/'; }
int rmdir(const char *path) {
    char p[PATH];
    if (!clean(path, p)) return -1;
    Node *n = find(p);
    if (!n || !n->dir) { errno = n ? ENOTDIR : ENOENT; return -1; }
    for (int i = 0; i < NODES; i++) if (g_nodes[i].used && !g_nodes[i].dead && below(g_nodes[i].path, p)) { errno = ENOTEMPTY; return -1; }
    drop(n);
    return 0;
}
/* The one command the host gives a shell that means something here: rm -rf 'FOLDER' (Rec demo's own temporary folder, host/demo.h). */
int system(const char *c) {
    char p[PATH], q[PATH];
    size_t n = c ? strlen(c) : 0;
    if (n < 11 || n > PATH || strncmp(c, "rm -rf '", 8) || c[n - 1] != '\'' || strchr(c + 8, '\'') != c + n - 1) return nosys();
    memcpy(q, c + 8, n - 9);
    q[n - 9] = 0;
    if (!clean(q, p) || is_root(p)) return -1;
    for (int i = 0; i < NODES; i++) if (g_nodes[i].used && !g_nodes[i].dead && (below(g_nodes[i].path, p) || !strcmp(g_nodes[i].path, p))) {
        int tell = !g_nodes[i].dir && kept(g_nodes[i].path);
        memcpy(q, g_nodes[i].path, PATH);
        drop(&g_nodes[i]);
        if (tell) web_gone(q);
    }
    return 0;
}
int remove(const char *path) { char p[PATH]; if (!clean(path, p)) return -1; Node *n = find(p); return n && n->dir ? rmdir(p) : unlink(p); }
int rename(const char *a, const char *b) {
    char p[PATH], q[PATH];
    if (!clean(a, p) || !clean(b, q)) return -1;
    Node *n = find(p), *old = find(q);
    if (!n) { errno = ENOENT; return -1; }
    if (n == old) return 0;
    if (!parent_ok(q)) return -1;
    if (old && (old->dir || n->dir)) { errno = EEXIST; return -1; }
    if (old) drop(old);
    size_t k = strlen(p);
    if (n->dir) for (int i = 0; i < NODES; i++) if (g_nodes[i].used && !g_nodes[i].dead && below(g_nodes[i].path, p)) {       /* what is in the folder moves with it */
        char was[PATH], now[2 * PATH];
        snprintf(was, sizeof was, "%s", g_nodes[i].path);
        snprintf(now, sizeof now, "%s%s", q, was + k);
        if (strlen(now) >= PATH) { errno = ENAMETOOLONG; return -1; }
        memcpy(g_nodes[i].path, now, strlen(now) + 1);
        if (!g_nodes[i].dir) { if (kept(was)) web_gone(was); if (kept(now)) web_saved(now); }
    }
    snprintf(n->path, sizeof n->path, "%s", q);
    if (!n->dir) { if (kept(p)) web_gone(p); if (kept(q)) web_saved(q); }
    return 0;
}
DIR *opendir(const char *path) {
    char p[PATH];
    if (!clean(path, p)) return NULL;
    Node *n = find(p);
    if (!is_root(p) && (!n || !n->dir)) { errno = n ? ENOTDIR : ENOENT; return NULL; }
    DIR *d = calloc(1, sizeof *d);
    if (d) snprintf(d->path, sizeof d->path, "%s", is_root(p) ? "" : p);
    return d;
}
struct dirent *readdir(DIR *d) {
    size_t k = strlen(d->path);
    while (d->at < NODES) {
        const Node *n = &g_nodes[d->at++];
        if (!n->used || n->dead || !below(n->path, d->path) || strchr(n->path + k + 1, '/')) continue;
        snprintf(d->e.d_name, sizeof d->e.d_name, "%s", n->path + k + 1);
        return &d->e;
    }
    return NULL;
}
int closedir(DIR *d) { free(d); return 0; }
int statvfs(const char *restrict p, struct statvfs *restrict sv) {
    struct stat st;
    memset(sv, 0, sizeof *sv);
    if (stat(p, &st) != 0) return -1;
    sv->f_bsize = sv->f_frsize = 4096;
    sv->f_blocks = g_space_total / 4096; sv->f_bfree = sv->f_bavail = g_space_free / 4096;
    return 0;
}
ssize_t readlink(const char *restrict p, char *restrict b, size_t n) { (void)p; (void)b; (void)n; errno = EINVAL; return -1; }
char *getcwd(char *b, size_t n) { if (n < 2) return NULL; b[0] = '/'; b[1] = 0; return b; }
char *mkdtemp(char *t) { return mkdir(t, 0700) == 0 ? t : NULL; }
char *SDL_GetBasePath(void) { return strdup("/program/"); }

static int mkdirs(const char *p) {
    char d[PATH];
    snprintf(d, sizeof d, "%s", p);
    for (char *s = d + 1; (s = strchr(s, '/')); s++) { *s = 0; if (!find(d) && !add(d, 1)) return 0; *s = '/'; }
    return 1;
}
WEB_EXPORT(web_fs_keep) void web_fs_keep(const char *dir) { clean(dir, g_keep); }
WEB_EXPORT(web_fs_space) void web_fs_space(double total, double avail) { g_space_total = (uint64_t)total; g_space_free = (uint64_t)avail; }
/* A file as the page has it (its folders are made): 1, or 0 when it does not fit. The page is not told of it. */
WEB_EXPORT(web_fs_put) int web_fs_put(const char *path, const uint8_t *b, size_t len, double mtime) {
    char p[PATH];
    if (!clean(path, p) || is_root(p) || !mkdirs(p)) return 0;
    Node *n = find(p);
    if (n && n->dir) return 0;
    if (!n && !(n = add(p, 0))) return 0;
    truncate_node(n);
    if (node_write(n, 0, b, len) != len) { drop(n); return 0; }
    n->mtime = mtime > 0 ? (time_t)mtime : time(NULL);
    return 1;
}
WEB_EXPORT(web_fs_stub) int web_fs_stub(const char *path, size_t size) {
    char p[PATH];
    if (!clean(path, p) || is_root(p) || !mkdirs(p) || find(p)) return 0;
    Node *n = add(p, 0);
    if (!n) return 0;
    n->stub = 1; n->size = size;
    return 1;
}
WEB_EXPORT(web_fs_size) double web_fs_size(const char *path) { char p[PATH]; Node *n = clean(path, p) ? find(p) : NULL; return n && !n->dir ? (double)n->size : -1; }
WEB_EXPORT(web_fs_read) size_t web_fs_read(const char *path, size_t at, uint8_t *out, size_t len) { char p[PATH]; Node *n = clean(path, p) ? find(p) : NULL; return n && !n->dir && !n->stub ? node_read(n, at, out, len) : 0; }
/* The i-th file below `dir` ("" at the end), for the page's list of what it can save to the computer. */
WEB_EXPORT(web_fs_list) const char *web_fs_list(const char *dir, int i) {
    char d[PATH];
    if (clean(dir, d)) for (int k = 0; k < NODES; k++) if (g_nodes[k].used && !g_nodes[k].dead && !g_nodes[k].dir && below(g_nodes[k].path, d) && i-- == 0) return g_nodes[k].path;
    return "";
}
WEB_EXPORT(web_env) void web_env(const char *k, const char *v) { setenv(k, v, 1); }

/* ---- threads that run where they are made's next stop --------------------------------------------------------------------------------------------------------- */
enum { THREADS = 4 };
static struct { SDL_ThreadFunction f; void *ud; SDL_Thread h; int used, ran; } g_thr[THREADS];
static int g_in_thread, g_ticking;
static double g_ticked;
static void thread_tick(void) {                                     /* called by the clock calls: inside a job, the window's progress box moves four times a second */
    if (!g_in_thread || g_ticking || web_now() - g_ticked < 250) return;
    g_ticking = 1;
    platform_progress();
    g_ticked = web_now();
    g_ticking = 0;
}
static void run_thread(int i) {
    if (g_thr[i].ran) return;
    g_thr[i].ran = 1;
    g_in_thread++; g_ticked = web_now();
    g_thr[i].h.rc = g_thr[i].f(g_thr[i].ud);
    g_in_thread--;
}
SDL_Thread *SDL_CreateThread(SDL_ThreadFunction f, const char *name, void *ud) {
    (void)name;
    for (int i = 0; i < THREADS; i++) if (!g_thr[i].used) { memset(&g_thr[i], 0, sizeof g_thr[i]); g_thr[i].f = f; g_thr[i].ud = ud; g_thr[i].used = 1; return &g_thr[i].h; }
    return NULL;
}
void SDL_WaitThread(SDL_Thread *t, int *rc) { for (int i = 0; i < THREADS; i++) if (g_thr[i].used && &g_thr[i].h == t) { run_thread(i); if (rc) *rc = t->rc; g_thr[i].used = 0; } }
int platform_threads(void) { int n = 0; for (int i = 0; i < THREADS; i++) if (g_thr[i].used && !g_thr[i].ran) { run_thread(i); n++; } return n; }
SDL_mutex *SDL_CreateMutex(void) { return calloc(1, sizeof(SDL_mutex)); }
void SDL_DestroyMutex(SDL_mutex *m) { free(m); }
SDL_sem *SDL_CreateSemaphore(Uint32 n) { SDL_sem *s = calloc(1, sizeof *s); if (s) s->n = (int)n; return s; }
void SDL_DestroySemaphore(SDL_sem *s) { free(s); }
void SDL_free(void *p) { free(p); }

/* ---- events, pads, sound, the window --------------------------------------------------------------------------------------------------------------------------- */
enum { EVENTS = 256 };
static SDL_Event g_ev[EVENTS];
static unsigned g_ev_r, g_ev_w;
int SDL_PushEvent(SDL_Event *e) { if (g_ev_w - g_ev_r >= EVENTS) return 0; g_ev[g_ev_w++ % EVENTS] = *e; return 1; }
static double g_turn_at;
void platform_turn(void) { g_turn_at = web_now(); }
int SDL_PollEvent(SDL_Event *e) {                                   /* a job that takes the whole turn (Rec demo) gets no messages: Escape reaches it another way */
    if (g_ev_r == g_ev_w && web_now() - g_turn_at > 1000 && web_cancel()) { *e = (SDL_Event){.key = {.type = SDL_KEYDOWN, .state = 1, .keysym = {.sym = SDLK_ESCAPE}}}; return 1; }
    if (g_ev_r == g_ev_w) return 0; *e = g_ev[g_ev_r++ % EVENTS];
    return 1;
}
int SDL_WaitEventTimeout(SDL_Event *e, int ms) { if (SDL_PollEvent(e)) return 1; SDL_Delay((Uint32)ms); return SDL_PollEvent(e); }
const char *SDL_GetKeyName(SDL_Keycode k) {
    static char b[8];
    static const struct { SDL_Keycode k; const char *n; } T[] = {{SDLK_BACKSPACE, "Backspace"}, {SDLK_TAB, "Tab"}, {SDLK_RETURN, "Return"}, {SDLK_ESCAPE, "Escape"}, {SDLK_SPACE, "Space"}, {SDLK_DELETE, "Delete"},
        {SDLK_UP, "Up"}, {SDLK_DOWN, "Down"}, {SDLK_LEFT, "Left"}, {SDLK_RIGHT, "Right"}, {SDLK_HOME, "Home"}, {SDLK_END, "End"}, {SDLK_PAGEUP, "PageUp"}, {SDLK_PAGEDOWN, "PageDown"}, {SDLK_PAUSE, "Pause"}, {SDLK_KP_ENTER, "Keypad Enter"}};
    for (size_t i = 0; i < sizeof T / sizeof *T; i++) if (T[i].k == k) return T[i].n;
    if (k >= SDLK_F1 && k <= SDLK_F12) snprintf(b, sizeof b, "F%d", (int)(k - SDLK_F1) + 1);
    else if (k > 32 && k < 127) snprintf(b, sizeof b, "%c", k >= 'a' && k <= 'z' ? k - 32 : k);
    else b[0] = 0;
    return b;
}
static SDL_Joystick g_joy;
static char g_joy_name[64];
static uint32_t g_joy_held;
int SDL_NumJoysticks(void) { return g_joy_name[0] != 0; }
const char *SDL_JoystickNameForIndex(int i) { return i == 0 ? g_joy_name : NULL; }
SDL_Joystick *SDL_JoystickOpen(int i) { return i == 0 ? &g_joy : NULL; }
SDL_Joystick *SDL_JoystickFromInstanceID(SDL_JoystickID i) { return i == 0 ? &g_joy : NULL; }
Uint8 SDL_JoystickGetButton(SDL_Joystick *j, int b) { (void)j; return b >= 0 && b < 32 ? g_joy_held >> b & 1 : 0; }
void platform_button(int b, int down) {
    if (b < 0 || b > 31) return;
    if (down) g_joy_held |= 1u << b; else g_joy_held &= ~(1u << b);
    SDL_Event e = {.jbutton = {.type = down ? SDL_JOYBUTTONDOWN : SDL_JOYBUTTONUP, .button = (Uint8)b, .state = (Uint8)(down != 0)}};
    SDL_PushEvent(&e);
}
WEB_EXPORT(web_joy) void web_joy(const char *name) { snprintf(g_joy_name, sizeof g_joy_name, "%s", name); }

static SDL_AudioSpec g_spec;
static int g_dev, g_paused;
SDL_AudioDeviceID SDL_OpenAudioDevice(const char *n, int cap, const SDL_AudioSpec *want, SDL_AudioSpec *got, int allow) { (void)n; (void)cap; (void)allow; g_spec = *want; if (got) *got = *want; g_dev = 1; g_paused = 1; return 2; }
void SDL_CloseAudioDevice(SDL_AudioDeviceID d) { (void)d; g_dev = 0; }
void SDL_PauseAudioDevice(SDL_AudioDeviceID d, int on) { (void)d; g_paused = on; }
int platform_audio(int16_t *out, int frames) {
    if (!g_dev || g_paused || !g_spec.callback || g_in_thread) return 0;
    g_spec.callback(g_spec.userdata, (Uint8 *)out, frames * 4);
    return 1;
}

static SDL_Window g_window; static SDL_Renderer g_renderer; static SDL_Texture g_texture;
static uint8_t *g_rgba;
static int g_tw, g_th, g_changed;
SDL_Window *SDL_CreateWindow(const char *t, int x, int y, int w, int h, Uint32 f) { (void)t; (void)x; (void)y; (void)w; (void)h; (void)f; return &g_window; }
SDL_Renderer *SDL_CreateRenderer(SDL_Window *w, int i, Uint32 f) { (void)w; (void)i; (void)f; return &g_renderer; }
SDL_Texture *SDL_CreateTexture(SDL_Renderer *r, Uint32 fmt, int access, int w, int h) { (void)r; (void)fmt; (void)access; free(g_rgba); g_rgba = malloc((size_t)w * (size_t)h * 4); g_tw = w; g_th = h; return g_rgba ? &g_texture : NULL; }
int SDL_UpdateTexture(SDL_Texture *t, const SDL_Rect *r, const void *px, int pitch) {     /* 0xAARRGGBB words to the page's R G B A bytes; the same picture again is not sent again */
    const uint32_t *in = px;
    uint32_t *out = (uint32_t *)(void *)g_rgba, diff = 0;
    (void)t; (void)r; (void)pitch;
    for (int i = 0; i < g_tw * g_th; i++) { uint32_t v = in[i], o = 0xFF000000u | (v & 0xFF00u) | (v & 0xFFu) << 16 | (v >> 16 & 0xFFu); diff |= o ^ out[i]; out[i] = o; }
    if (diff) g_changed = 1;
    return 0;
}
void SDL_RenderPresent(SDL_Renderer *r) { (void)r; if (g_changed) web_present(g_rgba, g_tw, g_th); g_changed = 0; }
SDL_Surface *SDL_CreateRGBSurfaceFrom(void *px, int w, int h, int depth, int pitch, Uint32 r, Uint32 g, Uint32 b, Uint32 a) {
    (void)depth; (void)r; (void)g; (void)b; (void)a;
    SDL_Surface *s = calloc(1, sizeof *s);
    if (s) *s = (SDL_Surface){px, w, h, pitch};
    return s;
}
int SDL_SaveBMP(SDL_Surface *s, const char *path) {                 /* 24 bits a pixel, bottom row first: every program opens it */
    FILE *f = fopen(path, "wb");
    if (!f) return -1;
    uint32_t row = ((uint32_t)s->w * 3 + 3) & ~3u, size = row * (uint32_t)s->h, head[13] = {0x4D420000u, 54 + size, 0, 54, 40, (uint32_t)s->w, (uint32_t)s->h, 24u << 16 | 1, 0, size, 2835, 2835, 0};
    uint8_t *b = malloc(row);
    uint32_t zero = 0;
    fwrite((char *)head + 2, 1, sizeof head - 2, f);
    fwrite(&zero, 1, 4, f);
    for (int y = s->h - 1; b && y >= 0; y--) {
        const uint8_t *in = s->px + y * s->pitch;
        memset(b, 0, row);
        for (int x = 0; x < s->w; x++) for (int c = 0; c < 3; c++) b[x * 3 + c] = in[x * 4 + c];
        fwrite(b, 1, row, f);
    }
    int ok = b && !ferror(f);
    free(b);
    return fclose(f) == 0 && ok ? 0 : -1;
}
void SDL_FreeSurface(SDL_Surface *s) { free(s); }
