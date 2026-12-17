/* Copyright 2026 ansiapps. MIT. The two things Pockette lets an app ask for its sound (docs/PERFORMANCE.md, "Using the R36S's own help"):
 *  - rt_ask_fifo(): the calling thread asks SCHED_FIFO. Only for a thread that blocks between buffers and cannot spin (the SDL audio callback when the emulation
 *    thread makes the machine's sound: it then only copies a ring and mixes the preview). A refusal is normal. Not asked off Linux.
 *  - clock_hold(): Pockette's CPU clock hold (its docs/APPS.md): a file named by this process's ID in /run/pockette/cpu-hold/ (empty: 1296 MHz, the most a hold
 *    gets) keeps the clock up while sound plays, so a burst of work is not made on a slow clock the governor has not yet raised. Nothing is done where the
 *    folder is absent (another system, a Mac); the file goes when the sound stops or the program ends, and Pockette drops a dead process's file.
 * Neither has run on a unit. $FM1NTT_CPU_HOLD_DIR points the hold somewhere else (the self-test). */
#ifndef FM1NTT_RTCLOCK_H
#define FM1NTT_RTCLOCK_H
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
#ifdef __linux__
#include <pthread.h>
#include <sched.h>
#endif

/* 1: granted, -errno: refused, 0: not asked here. */
static int rt_ask_fifo(int prio) {
#ifdef __linux__
    struct sched_param p = {.sched_priority = prio};
    int e = pthread_setschedparam(pthread_self(), SCHED_FIFO, &p);
    return e ? -e : 1;
#else
    (void)prio;
    return 0;
#endif
}

static char g_hold_path[300];
static int g_hold_seen;                  /* the hold was asked for at least once and the folder was there */
static const char *clock_hold_dir(void) { const char *d = getenv("FM1NTT_CPU_HOLD_DIR"); return d && *d ? d : "/run/pockette/cpu-hold"; }
static void clock_hold(int on);
static void clock_release(void) { clock_hold(0); }
static void clock_hold(int on) {
    if (!on) {
        if (g_hold_path[0]) { remove(g_hold_path); g_hold_path[0] = 0; }
        return;
    }
    if (g_hold_path[0]) return;
    const char *dir = clock_hold_dir();
    if (access(dir, W_OK) != 0) return;
    snprintf(g_hold_path, sizeof g_hold_path, "%s/%ld", dir, (long)getpid());
    FILE *f = fopen(g_hold_path, "w");
    if (f) { static int reg; fclose(f); g_hold_seen = 1; if (!reg) { reg = 1; atexit(clock_release); } }
    else g_hold_path[0] = 0;
}
#endif
