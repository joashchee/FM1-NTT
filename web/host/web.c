/* FM1-NTT in a page: the host (host/fm1ntt.c) as it is, driven a turn at a time by web/public/worker.js. MIT.
 * The page calls web_start once, then web_turn about 60 times a second and web_audio whenever the sound queue has room; it hands over keys, pad buttons, MIDI and
 * files, and gets pictures, sound and finished files back (web/host/platform.c). Nothing here decides how the app behaves: that is the host's. */
#define main fm1ntt_command_line                          /* the command line's own main is not used here (and left out by the linker) */
#include "../../host/fm1ntt.c"
#undef main
#include "platform.h"

static App g_app;
static Win g_win;
static int g_open;

WEB_EXPORT(web_start) int web_start(void) {
    setenv("FM1NTT_NO_MIDI_IN", "1", 1);                   /* both are loops for a thread of their own, and a thread here runs to its end at once */
    setenv("FM1NTT_NO_EMU_THREAD", "1", 1);
    app_defaults(&g_app);
    if (app_open(&g_app, &g_win, NULL, 0, 0, NULL, 0) != 0) return 1;
    g_app.min.mu = SDL_CreateMutex();                      /* the reader's ring only, filled by web_midi: its thread is for a computer's own devices */
    g_app.min_on = 1;
    g_app.panel = PANEL_FILES;                             /* nothing is loaded and there is no command line: the list of what can be */
    say(&g_app, 0, "Pick a firmware and press A twice (Enter), or add your own file with the button on the page", NULL);
    g_open = 1;
    return 0;
}
/* 0 running, 1 the person chose Quit (everything is closed). */
WEB_EXPORT(web_turn) int web_turn(void) {
    if (!g_open) return 1;
    platform_turn();
    app_turn(&g_app, &g_win, 0);
    if (platform_threads()) app_turn(&g_app, &g_win, 0);   /* a job ran: its result shows at once */
    if (!g_app.quit) return 0;
    app_close(&g_app, &g_win);
    g_open = 0;
    return 1;
}
void platform_progress(void) {
    if (!g_app.job) return;
    draw_job_progress(g_win.canvas, &g_app);
    present(g_win.ren, g_win.tex, g_win.canvas);
}
WEB_EXPORT(web_audio) int web_audio(int16_t *out, int frames) { return g_open && frames > 0 && frames <= 4096 ? platform_audio(out, frames) : 0; }
WEB_EXPORT(web_key) void web_key(int sym, int down, int repeat) {
    SDL_Event e = {.key = {.type = down ? SDL_KEYDOWN : SDL_KEYUP, .state = (Uint8)(down != 0), .repeat = (Uint8)(repeat != 0), .keysym = {.sym = sym}}};
    SDL_PushEvent(&e);
}
WEB_EXPORT(web_button) void web_button(int b, int down) { platform_button(b, down); }
WEB_EXPORT(web_axis) void web_axis(int axis, int v) {
    if (axis < 0 || axis > 3) return;
    SDL_Event e = {.jaxis = {.type = SDL_JOYAXISMOTION, .axis = (Uint8)axis, .value = (Sint16)(v < -32768 ? -32768 : v > 32767 ? 32767 : v)}};
    SDL_PushEvent(&e);
}
/* The FM-1's own controls, for the page's touch panel: a matrix id 0 to 40, an encoder 0 to 6. */
WEB_EXPORT(web_matrix) void web_matrix(int id, int down) { if (g_open && id >= 0 && id <= 40) { g_app.last_input_ms = SDL_GetTicks(); key_id(&g_app, id, down != 0); g_win.dirty = 1; } }
WEB_EXPORT(web_encoder) void web_encoder(int i, int clicks) { if (g_open && i >= 0 && i < FM1_ENCODERS && clicks > -64 && clicks < 64) { g_app.last_input_ms = SDL_GetTicks(); enc(&g_app, i, clicks); g_win.dirty = 1; } }
/* A whole MIDI message from Web MIDI, and which inputs are open. */
WEB_EXPORT(web_midi) void web_midi(int a, int b, int c, int n) { if (g_open && n >= 1 && n <= 3) { uint8_t m[3] = {(uint8_t)a, (uint8_t)b, (uint8_t)c}; midi_in_push(&g_app.min, m, n); } }
WEB_EXPORT(web_midi_devices) void web_midi_devices(int n, const char *first) { g_app.min.devs = n; snprintf(g_app.min.name, sizeof g_app.min.name, "%s", first); g_win.dirty = 1; }
/* The page put files in the app's folder: list them again, and when `path` is not "" pick that one and open it as A does. */
WEB_EXPORT(web_added) int web_added(const char *path) {
    if (!g_open) return 0;
    scan_files(&g_app);
    g_win.dirty = 1;
    for (int i = 0; path[0] && i < g_app.nfiles; i++) if (!strcmp(g_app.fpaths[i], path)) {
        g_app.file_sel = i;
        if (has_ext(path, ".fm1i")) open_instrument(&g_app, path);
        else if (has_ext(path, ".syx")) open_syx(&g_app, path);
        else load_start(&g_app, path, has_ext(path, ".bin"), FM1_ENTRY_FELUCCA);
        return 1;
    }
    return 0;
}
WEB_EXPORT(web_stop_all) void web_stop_all(void) { if (g_open) panic_all(&g_app); }       /* the page lost the keyboard: no note may hang */
WEB_EXPORT(web_save) void web_save(void) { if (g_open) persist_save(&g_app, 1, SDL_GetTicks()); }   /* the page may be going away */
/* What a screen reader is told, and the tests read: the panel, the firmware, how it runs, the last message; tabs between. */
WEB_EXPORT(web_status) const char *web_status(void) {
    static char b[400];
    snprintf(b, sizeof b, "%s\t%s\t%s\t%s", PX_PANEL_NAMES[g_app.panel % PANEL_COUNT], g_app.file, !fm1ntt_loaded(g_app.m) ? "none" : g_app.paused ? "paused" : fm1ntt_halted(g_app.m) ? "halted" : "running", g_app.msg);
    return b;
}
WEB_EXPORT(web_jit_blocks) int web_jit_blocks(void) { char j[1024]; int c = -1, g = -1; if (fm1ntt_jit_report(g_app.m, j, sizeof j)) mon_parse_jit(j, &c, &g); return c; }
/* Which parts of the picture matter now, for a page too narrow to show all of it: 0 Standard (the FM-1's screen 240 x 240, the panel at its right), 1 Zoomed (the
 * screen 480 x 480, the narrow panel), 2 something centred over the window (a menu, a job's progress, the splash, Rec demo), 3 the demo player (the whole window). */
WEB_EXPORT(web_view) int web_view(void) {
    if (!g_open || g_app.menu_kind || g_app.job || g_app.want_demo) return 2;
    return g_app.pl.on ? 3 : g_app.mode == MODE_ZOOMED;
}
