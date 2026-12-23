/* FM1-NTT web platform: the part of this header the host (host/fm1ntt.c) uses, implemented in web/host/platform.c. MIT. */
#ifndef FM1NTT_WEB_MATH_H
#define FM1NTT_WEB_MATH_H
double sin(double x);
double cos(double x);
double pow(double x, double y);
double exp(double x);
double log(double x);
double log10(double x);
static inline double sqrt(double x) { return __builtin_sqrt(x); }
static inline double floor(double x) { return __builtin_floor(x); }
static inline double ceil(double x) { return __builtin_ceil(x); }
static inline double fabs(double x) { return __builtin_fabs(x); }
static inline float fabsf(float x) { return __builtin_fabsf(x); }
static inline long lround(double x) { return (long)(x < 0 ? x - 0.5 : x + 0.5); }
#define M_PI 3.14159265358979323846
#define NAN __builtin_nanf("")
#define isnan(x) __builtin_isnan(x)
#define isfinite(x) __builtin_isfinite(x)
#endif
