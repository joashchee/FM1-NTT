/* FM1-NTT web platform: numbers to text and back (printf's and strtod's work), written fresh. MIT.
 * Prefixed names, no other part of the platform needed, so web/host/text_test.c compiles it natively and compares it with the system's own snprintf and strtod.
 * A double is printed exactly: value = m * 2^e is turned into decimal digits with a small big-number, then rounded half to even, as glibc and macOS do. */
#ifndef FM1NTT_WEB_TEXT_H
#define FM1NTT_WEB_TEXT_H
#include <stdarg.h>
#include <stddef.h>
#include <stdint.h>

typedef struct { char *b; size_t cap, n; } WtOut;                       /* n counts what was wanted, as snprintf's result does */
static inline void wt_c(WtOut *o, char c) { if (o->cap && o->n < o->cap - 1) o->b[o->n] = c; o->n++; }
static void wt_pad(WtOut *o, char c, int n) { while (n-- > 0) wt_c(o, c); }

/* The decimal digits of m * 2^e (m not 0): digits[0..n) most significant first, *point how many of them are before the decimal point (may be negative). n <= 1100. */
enum { WT_LIMBS = 130, WT_DIGITS = WT_LIMBS * 9 + 2 };
static int wt_digits(uint64_t m, int e, char *digits, int *point) {
    uint32_t a[WT_LIMBS];                                               /* base 1e9, least significant first */
    int n = 0, places = 0;
    while (m) { a[n++] = (uint32_t)(m % 1000000000u); m /= 1000000000u; }
    while (e > 0) {                                                     /* times 2^e */
        int s = e > 29 ? 29 : e;
        uint64_t c = 0;
        for (int i = 0; i < n; i++) { c += (uint64_t)a[i] << s; a[i] = (uint32_t)(c % 1000000000u); c /= 1000000000u; }
        if (c) a[n++] = (uint32_t)c;
        e -= s;
    }
    while (e < 0) {                                                     /* / 2^k is * 5^k / 10^k */
        int s = -e > 12 ? 12 : -e;
        uint32_t f = 1;
        for (int i = 0; i < s; i++) f *= 5;
        uint64_t c = 0;
        for (int i = 0; i < n; i++) { c += (uint64_t)a[i] * f; a[i] = (uint32_t)(c % 1000000000u); c /= 1000000000u; }
        if (c) a[n++] = (uint32_t)c;
        places += s; e += s;
    }
    char tmp[9];
    int k = 0;
    for (int i = n - 1; i >= 0; i--) {
        uint32_t v = a[i];
        for (int j = 8; j >= 0; j--) { tmp[j] = (char)('0' + v % 10); v /= 10; }
        int from = 0;
        if (i == n - 1) while (from < 8 && tmp[from] == '0') from++;
        for (int j = from; j < 9; j++) digits[k++] = tmp[j];
    }
    *point = k - places;
    return k;
}
/* Keeps the first `keep` digits (may be 0 or less), rounded half to even; returns how many are left (a carry out of the front moves *point). */
static int wt_round(char *d, int n, int keep, int *point) {
    if (keep >= n) return n;
    if (keep < 0) return 0;
    int up = d[keep] > '5';
    if (d[keep] == '5') {
        for (int i = keep + 1; i < n && !up; i++) up = d[i] != '0';
        if (!up) up = keep > 0 && ((d[keep - 1] - '0') & 1);
    }
    if (up) {
        int i = keep - 1;
        while (i >= 0 && d[i] == '9') d[i--] = '0';
        if (i >= 0) d[i]++;
        else { for (int j = keep; j > 0; j--) d[j] = d[j - 1]; d[0] = '1'; (*point)++; return keep + 1; }
    }
    return keep;
}

typedef struct { int left, plus, space, alt, zero, width, prec; } WtSpec;   /* prec -1: not given */
static void wt_body(WtOut *o, const WtSpec *s, const char *sign, const char *body, int len, int zeros) {
    int sl = 0;
    while (sign[sl]) sl++;
    int fill = s->width - sl - zeros - len;
    if (!s->left && !s->zero) wt_pad(o, ' ', fill);
    for (int i = 0; i < sl; i++) wt_c(o, sign[i]);
    if (!s->left && s->zero) wt_pad(o, '0', fill);
    wt_pad(o, '0', zeros);
    for (int i = 0; i < len; i++) wt_c(o, body[i]);
    if (s->left) wt_pad(o, ' ', fill);
}
static void wt_int(WtOut *o, WtSpec s, uint64_t v, int neg, unsigned base, int upper, int is_signed) {
    char t[72];
    int n = 72;
    const char *dg = upper ? "0123456789ABCDEF" : "0123456789abcdef";
    uint64_t x = v;
    while (x) { t[--n] = dg[x % base]; x /= base; }
    int len = 72 - n, zeros = 0;
    if (s.prec >= 0) { s.zero = 0; if (s.prec > len) zeros = s.prec - len; }
    else if (!len) t[--n] = '0', len = 1;
    if (base == 8 && s.alt && !zeros && t[n] != '0') zeros = 1;
    const char *sign = is_signed ? (neg ? "-" : s.plus ? "+" : s.space ? " " : "") : base == 16 && s.alt && v ? (upper ? "0X" : "0x") : "";
    wt_body(o, &s, sign, t + n, len, zeros);
}
static void wt_double(WtOut *o, WtSpec s, double v, char conv) {
    union { double d; uint64_t u; } bits = {.d = v};
    int neg = (int)(bits.u >> 63), ex = (int)(bits.u >> 52 & 2047), upper = conv >= 'A' && conv <= 'Z';
    uint64_t m = bits.u & ((1ULL << 52) - 1);
    const char *sign = neg ? "-" : s.plus ? "+" : s.space ? " " : "";
    if (upper) conv = (char)(conv + 32);
    if (ex == 2047) { s.zero = 0; wt_body(o, &s, sign, m ? (upper ? "NAN" : "nan") : (upper ? "INF" : "inf"), 3, 0); return; }
    char d[WT_DIGITS + 1];
    int n = 0, pt = 1, prec = s.prec < 0 ? 6 : s.prec > 400 ? 400 : s.prec;
    if (ex) m |= 1ULL << 52; else ex = 1;
    if (m) n = wt_digits(m, ex - 1075, d, &pt);
    char out[WT_DIGITS + 500];
    int k = 0, strip = 0, exp10 = 0, sci = conv == 'e';
    if (conv == 'g') {                                                  /* %g: `prec` significant digits, the shorter of %e and %f, no trailing zeros */
        if (!prec) prec = 1;
        int p2 = pt, n2 = n ? wt_round(d, n, prec, &p2) : 0;
        n = n2 > prec ? prec : n2; pt = p2;
        exp10 = n ? pt - 1 : 0;
        sci = exp10 < -4 || exp10 >= prec;
        prec = sci ? prec - 1 : prec - 1 - exp10;
        strip = !s.alt;
    }
    if (sci) {
        if (n) { n = wt_round(d, n, prec + 1, &pt); if (n > prec + 1) n = prec + 1; exp10 = pt - 1; }
        out[k++] = n ? d[0] : '0';
        if (prec > 0 || s.alt) out[k++] = '.';
        for (int i = 1; i <= prec; i++) out[k++] = i < n ? d[i] : '0';
    } else {
        if (n) n = wt_round(d, n, pt + prec, &pt);
        if (n <= 0 || pt <= 0) out[k++] = '0';
        else for (int i = 0; i < pt; i++) out[k++] = i < n ? d[i] : '0';
        if (prec > 0 || s.alt) out[k++] = '.';
        for (int i = 0; i < prec; i++) { int at = pt + i; out[k++] = n > 0 && at >= 0 && at < n ? d[at] : '0'; }
    }
    if (strip) {
        int dot = 0;
        for (int i = 0; i < k; i++) dot |= out[i] == '.';
        if (dot) { while (out[k - 1] == '0') k--; if (out[k - 1] == '.') k--; }
    }
    if (sci) {
        int x = exp10 < 0 ? -exp10 : exp10;
        out[k++] = upper ? 'E' : 'e'; out[k++] = exp10 < 0 ? '-' : '+';
        if (x >= 100) out[k++] = (char)('0' + x / 100);
        out[k++] = (char)('0' + x / 10 % 10); out[k++] = (char)('0' + x % 10);
    }
    wt_body(o, &s, sign, out, k, 0);
}

static int wt_vsnprintf(char *b, size_t cap, const char *f, va_list ap) {
    WtOut o = {b, cap, 0};
    for (; *f; f++) {
        if (*f != '%') { wt_c(&o, *f); continue; }
        WtSpec s = {0, 0, 0, 0, 0, 0, -1};
        for (f++;; f++) { if (*f == '-') s.left = 1; else if (*f == '+') s.plus = 1; else if (*f == ' ') s.space = 1; else if (*f == '#') s.alt = 1; else if (*f == '0') s.zero = 1; else break; }
        if (*f == '*') { s.width = va_arg(ap, int); if (s.width < 0) { s.left = 1; s.width = -s.width; } f++; }
        else while (*f >= '0' && *f <= '9') s.width = s.width * 10 + *f++ - '0';
        if (*f == '.') {
            f++; s.prec = 0;
            if (*f == '*') { s.prec = va_arg(ap, int); f++; } else while (*f >= '0' && *f <= '9') s.prec = s.prec * 10 + *f++ - '0';
        }
        int lng = 0, wide = 0;                                          /* wide: a size_t or a long, whatever this machine's are */
        for (;; f++) { if (*f == 'l') lng++; else if (*f == 'z' || *f == 't') wide = 1; else if (*f == 'j' || *f == 'q') lng = 2; else if (*f != 'h') break; }
        if (s.left) s.zero = 0;
        switch (*f) {
        case 'd': case 'i': {
            long long v = lng >= 2 ? va_arg(ap, long long) : wide ? (long long)va_arg(ap, ptrdiff_t) : lng ? va_arg(ap, long) : va_arg(ap, int);
            wt_int(&o, s, v < 0 ? 0 - (uint64_t)v : (uint64_t)v, v < 0, 10, 0, 1);
        } break;
        case 'u': case 'x': case 'X': case 'o': {
            uint64_t v = lng >= 2 ? va_arg(ap, unsigned long long) : wide ? va_arg(ap, size_t) : lng ? va_arg(ap, unsigned long) : va_arg(ap, unsigned);
            wt_int(&o, s, v, 0, *f == 'u' ? 10 : *f == 'o' ? 8 : 16, *f == 'X', 0);
        } break;
        case 'p': s.alt = 1; wt_int(&o, s, (uint64_t)(uintptr_t)va_arg(ap, void *), 0, 16, 0, 0); break;
        case 'c': { char c = (char)va_arg(ap, int); s.zero = 0; wt_body(&o, &s, "", &c, 1, 0); } break;
        case 's': {
            const char *t = va_arg(ap, const char *);
            if (!t) t = "(null)";
            int n = 0;
            while ((s.prec < 0 || n < s.prec) && t[n]) n++;
            s.zero = 0;
            wt_body(&o, &s, "", t, n, 0);
        } break;
        case 'f': case 'F': case 'e': case 'E': case 'g': case 'G': wt_double(&o, s, va_arg(ap, double), *f); break;
        case '%': wt_c(&o, '%'); break;
        case 0: f--; break;
        default: wt_c(&o, '%'); wt_c(&o, *f); break;
        }
    }
    if (cap) b[o.n < cap ? o.n : cap - 1] = 0;
    return (int)o.n;
}

/* Whole numbers, in a base (0: by the prefix), clamped as strtoull does. */
static unsigned long long wt_strtoull(const char *s, char **end, int base, int *neg) {
    const char *p = s;
    while (*p == ' ' || (*p >= 9 && *p <= 13)) p++;
    *neg = *p == '-';
    if (*p == '-' || *p == '+') p++;
#define WT_DIGIT(c) ((c) >= '0' && (c) <= '9' ? (c) - '0' : (c) >= 'a' && (c) <= 'z' ? (c) - 87 : (c) >= 'A' && (c) <= 'Z' ? (c) - 55 : 99)
    if ((base == 0 || base == 16) && p[0] == '0' && (p[1] == 'x' || p[1] == 'X') && WT_DIGIT(p[2]) < 16) { p += 2; base = 16; }
    else if (base == 0) base = *p == '0' ? 8 : 10;
    unsigned long long v = 0;
    int any = 0, over = 0;
    for (; WT_DIGIT(*p) < base; p++) {
        unsigned d = (unsigned)WT_DIGIT(*p);
        any = 1;
        if (v > (~0ULL - d) / (unsigned)base) over = 1; else v = v * (unsigned)base + d;
    }
    if (end) *end = (char *)(any ? p : s);
    return over ? ~0ULL : v;
}
/* A decimal number. Exact for up to 15 digits and powers of ten up to 22 (every number this app writes); beyond that within a unit or two in the last place. */
static double wt_strtod(const char *s, char **end) {
    static const double P10[23] = {1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16, 1e17, 1e18, 1e19, 1e20, 1e21, 1e22};
    const char *p = s;
    while (*p == ' ' || (*p >= 9 && *p <= 13)) p++;
    int neg = *p == '-', any = 0, ex = 0;
    if (*p == '-' || *p == '+') p++;
    uint64_t m = 0;
    for (int dot = 0;; p++) {
        if (*p == '.' && !dot) { dot = 1; continue; }
        if (*p < '0' || *p > '9') break;
        any = 1;
        if (m < 100000000000000000ULL) { m = m * 10 + (uint64_t)(*p - '0'); ex -= dot; } else ex += !dot;
    }
    if (!any) { if (end) *end = (char *)s; return 0; }
    if (*p == 'e' || *p == 'E') {
        const char *q = p + 1;
        int en = *q == '-', x = 0;
        if (*q == '-' || *q == '+') q++;
        if (*q >= '0' && *q <= '9') { for (; *q >= '0' && *q <= '9'; q++) if (x < 10000) x = x * 10 + *q - '0'; ex += en ? -x : x; p = q; }
    }
    if (end) *end = (char *)p;
    double v = (double)m;
    if (m) {
        while (ex > 0 && v <= 1.7976931348623157e308) { int k = ex > 22 ? 22 : ex; v *= P10[k]; ex -= k; }
        while (ex < 0 && v > 0) { int k = -ex > 22 ? 22 : -ex; v /= P10[k]; ex += k; }
    }
    return neg ? -v : v;
}
#endif
