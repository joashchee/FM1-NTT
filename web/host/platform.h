/* FM1-NTT web platform: what web/host/web.c uses of web/host/platform.c. MIT. */
#ifndef FM1NTT_WEB_PLATFORM_H
#define FM1NTT_WEB_PLATFORM_H
#include <stdint.h>
#define WEB_EXPORT(name) __attribute__((export_name(#name)))
void platform_turn(void);                                /* a turn of the app begins */
int platform_threads(void);                              /* runs the jobs waiting, each to its end; how many ran */
void platform_progress(void);                            /* web.c: draw the job's progress box and show it */
int platform_audio(int16_t *out, int frames);            /* one buffer from the host's callback; 0 when the sound device is closed or paused */
void platform_button(int b, int down);                   /* a pad button, by the R36S's raw number */
#endif
