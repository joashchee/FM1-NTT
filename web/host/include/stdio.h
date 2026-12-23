/* FM1-NTT web platform: the part of this header the host (host/fm1ntt.c) uses, implemented in web/host/platform.c. MIT. */
#ifndef FM1NTT_WEB_STDIO_H
#define FM1NTT_WEB_STDIO_H
#include <stdarg.h>
#include <stddef.h>
typedef struct WebFile FILE;
extern FILE *const stdout, *const stderr;
#define EOF (-1)
enum { SEEK_SET, SEEK_CUR, SEEK_END };
enum { _IOFBF, _IOLBF, _IONBF };
FILE *fopen(const char *restrict path, const char *restrict mode);
int fclose(FILE *f);
size_t fread(void *restrict p, size_t s, size_t n, FILE *restrict f);
size_t fwrite(const void *restrict p, size_t s, size_t n, FILE *restrict f);
int fseek(FILE *f, long off, int whence);
long ftell(FILE *f);
void rewind(FILE *f);
int fflush(FILE *f);
int feof(FILE *f);
int ferror(FILE *f);
int fgetc(FILE *f);
char *fgets(char *restrict s, int n, FILE *restrict f);
int fputc(int c, FILE *f);
int fputs(const char *restrict s, FILE *restrict f);
int puts(const char *s);
int fileno(FILE *f);
int setvbuf(FILE *f, char *b, int mode, size_t n);
FILE *popen(const char *cmd, const char *mode);
int pclose(FILE *f);
int remove(const char *path);
int rename(const char *a, const char *b);
void perror(const char *s);
__attribute__((format(printf, 1, 2))) int printf(const char *restrict fmt, ...);
__attribute__((format(printf, 2, 3))) int fprintf(FILE *restrict f, const char *restrict fmt, ...);
__attribute__((format(printf, 3, 4))) int snprintf(char *restrict b, size_t n, const char *restrict fmt, ...);
int vsnprintf(char *restrict b, size_t n, const char *restrict fmt, va_list ap);
int vfprintf(FILE *restrict f, const char *restrict fmt, va_list ap);
__attribute__((format(scanf, 2, 3))) int sscanf(const char *restrict s, const char *restrict fmt, ...);
__attribute__((format(scanf, 2, 3))) int fscanf(FILE *restrict f, const char *restrict fmt, ...);
#endif
