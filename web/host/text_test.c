/* web/host/text.h against this computer's own snprintf and strtod (native; web/host.test.ts builds and runs it). Prints the count, exits 1 on a difference. MIT. */
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "text.h"
static int bad, ran;
__attribute__((format(printf, 1, 2))) static void same(const char *f, ...) {
    char a[2048], b[2048];
    va_list x, y;
    va_start(x, f); va_copy(y, x);
    int n = wt_vsnprintf(a, sizeof a, f, x), m = vsnprintf(b, sizeof b, f, y);
    va_end(x); va_end(y);
    ran++;
    if (n != m || strcmp(a, b)) { if (bad++ < 20) printf("%s: \"%s\" (%d), wanted \"%s\" (%d)\n", f, a, n, b, m); }
}
static uint64_t rs = 88172645463325252ULL;
static uint64_t rnd(void) { rs ^= rs << 13; rs ^= rs >> 7; rs ^= rs << 17; return rs; }
int main(void) {
    static const double V[] = {0, -0.0, 1, -1, 0.5, 1.5, 2.5, 0.05, 0.15, 0.25, 0.35, 9.995, 99.95, 999.5, 0.1, 1e-5, 1e-4, 123456, 1234567, 1e15, 1e16, 1e22, 1e100, 1.7976931348623157e308, 5e-324, 2.2250738585072014e-308, 3.14159265358979, 44100, 0.24, 1e300, INFINITY, -INFINITY};
    for (int k = 0; k < 60000; k++) {
        union { uint64_t u; double d; } r = {.u = rnd()};
        double v = k < (int)(sizeof V / sizeof *V) ? V[k] : k % 3 == 0 ? r.d : k % 3 == 1 ? (double)(int64_t)(r.u >> 40) / 1000.0 : (double)(r.u % 100000) / 8.0;
        if (isnan(v)) continue;
        same("%f|%.0f|%.1f|%.2f|%.3f|%8.2f|%-9.1f|%+.1f|%08.3f", v, v, v, v, v, v, v, v, v);
#ifndef __APPLE__   /* macOS keeps a zero C drops when a tie rounds ("1.080e+04" for %.4g of 10805); glibc agrees with this file */
        same("%.4g", v);
#endif
        same("%g|%.0g|%e|%.2e|%.0e|%.12g|%#.0f|%G", v, v, v, v, v, v, v, v);
        int i = (int)(uint32_t)r.u; long long l = (long long)rnd();
        same("%d|%5d|%-5d|%05d|%+d|% d|%.3d|%8.3d|%u|%x|%08X|%#x|%o|%i", i, i % 100, i % 100, i % 1000, i, i, i % 10, i % 10, (unsigned)i, (unsigned)i, (unsigned)i, (unsigned)i, (unsigned)i, i);
        same("%lld|%llu|%016llx|%ld|%zu|%.0d|%hu", l, (unsigned long long)l, (unsigned long long)l, (long)l, (size_t)l, 0, (unsigned short)i);
        char t[64];
        snprintf(t, sizeof t, "%.*g%s", 1 + (int)(r.u % 15), (double)(int64_t)(r.u >> 30) / 1024.0, k & 1 ? "x" : "");
        char *e1, *e2;
        ran++;
        if (wt_strtod(t, &e1) != strtod(t, &e2) || e1 != e2) { if (bad++ < 20) printf("strtod %s: %.17g wanted %.17g\n", t, wt_strtod(t, NULL), strtod(t, NULL)); }
    }
    same("%s|%10s|%-10s|%.3s|%-6.6s|%c|%3c|%%|%*d|%-*d|%.*s|%s", "abc", "abc", "abc", "abcdef", "abcdefgh", 'x', 'y', 6, 42, 6, 42, 2, "xyz", "");
    char small[5];
    if (wt_strtod("", NULL) != 0) bad++;
    { int neg; char *e; const char *z[] = {"0x1F", "017", "-42", "+7 ", "zz", "99999999999999999999999", "0x", ""}; for (int i = 0; i < 8; i++) { char *e2; unsigned long long w = strtoull(z[i], &e2, 0), g = wt_strtoull(z[i], &e, 0, &neg); if (neg) g = 0 - g; ran++; if (w != g || e != e2) { bad++; printf("strtoull %s: %llu wanted %llu\n", z[i], g, w); } } }
    { va_list none; memset(&none, 0, sizeof none); ran++; if (wt_vsnprintf(small, sizeof small, "abcdefgh", none) != 8 || strcmp(small, "abcd")) { bad++; printf("truncation\n"); } }
    printf("text: %d compared, %d differ\n", ran, bad);
    return bad != 0;
}
