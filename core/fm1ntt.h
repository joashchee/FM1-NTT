/* FM1-NTT core's C API (core/src/capi.rs). MIT. Every function tolerates NULL.
 * The matrix: ids 0..13 are buttons (FM1_BUTTON_NAMES), ids 14..40 are the 27 note keys F3..G5; encoders 0..6; one pot. */
#ifndef FM1NTT_H
#define FM1NTT_H
#include <stddef.h>
#include <stdint.h>

#define FM1_SCREEN_W 240
#define FM1_SCREEN_H 240
#define FM1_BUTTONS 14
#define FM1_KEY_BASE 14
#define FM1_KEYS 27
#define FM1_ENCODERS 7
#define FM1_SAMPLE_RATE 44100
#define FM1_ENTRY_FELUCCA 0x02000120u

typedef struct Handle fm1ntt_machine;

const char *fm1ntt_version(void);
fm1ntt_machine *fm1ntt_new(void);
void fm1ntt_free(fm1ntt_machine *m);
int fm1ntt_load_package(fm1ntt_machine *m, const uint8_t *bytes, size_t len);               /* .fwsc; 0 ok, -1 see fm1ntt_error */
int fm1ntt_load_raw(fm1ntt_machine *m, const uint8_t *bytes, size_t len, uint32_t entry);   /* raw XIP image; 0 ok, -1 */
int fm1ntt_loaded(const fm1ntt_machine *m);
size_t fm1ntt_render(fm1ntt_machine *m, int16_t *out, size_t frames, uint32_t max_insns);   /* stereo i16; returns real frames */
void fm1ntt_screen(fm1ntt_machine *m, uint32_t *out);                                       /* 240x240 words, 0x00RRGGBB */
uint32_t fm1ntt_lcd_revision(fm1ntt_machine *m);
void fm1ntt_key(fm1ntt_machine *m, int id, int down);                                       /* matrix id 0..40 */
void fm1ntt_encoder(fm1ntt_machine *m, int enc, int clicks);                                /* + clockwise */
void fm1ntt_pot(fm1ntt_machine *m, int value);                                              /* 0..1023 */
void fm1ntt_midi_in(fm1ntt_machine *m, int byte);
int fm1ntt_halted(fm1ntt_machine *m);
uint64_t fm1ntt_keys_down(fm1ntt_machine *m);                                               /* bit n = id n */
uint64_t fm1ntt_ms(fm1ntt_machine *m);                                                      /* emulated ms since boot */
void fm1ntt_jit(fm1ntt_machine *m, int on);                                                 /* off by default */
void fm1ntt_pace(fm1ntt_machine *m, int level);                                             /* main-loop pacing 0 (off, exact) to 3; off by default */
int fm1ntt_pace_level(fm1ntt_machine *m);
int fm1ntt_flash_part(fm1ntt_machine *m, const char *name);                                 /* the FM-1's flash chip by name: "p25q80"/"puya"/"stock" (default) or "uc25hq80"/"uc25"/"new"; 1 if set; before the first run, kept across a reset */
void fm1ntt_cpu1_survives(fm1ntt_machine *m, int on);                                       /* a fault on the second core: 0 halts the machine (default), 1 stops that core alone and core 0 goes on; kept across a reset */
size_t fm1ntt_cpu1_fault(fm1ntt_machine *m, unsigned char *out, size_t cap);                /* why core 1 stopped (copied, NUL-terminated if it fits); its length, 0 if it has not */
void fm1ntt_flaky_core1(fm1ntt_machine *m, double rate, unsigned long long seed);           /* core 1's RAM loads misread with this probability (0 = a good unit, the default); kept across a reset */
int fm1ntt_flaky_core1_stats(fm1ntt_machine *m, unsigned long long *loads, unsigned long long *misreads);   /* 1 and the counts when flaky, else 0 */
int fm1ntt_flash_part_known(const char *name);                                              /* 1 if `name` is one fm1ntt_flash_part knows (needs no machine) */
unsigned fm1ntt_flash_jedec(fm1ntt_machine *m);                                             /* its JEDEC id 0xMMTTCC, e.g. 0x856014 (Puya) or 0xB36014 (UC25HQ80); 0 for NULL */
const char *fm1ntt_error(void);                                                             /* last failure, "" when none */

/* ---- the sandbox panels' views ---- */
#define FM1_REGION_RAM 0
#define FM1_REGION_XIP 1
#define FM1_REGION_FLASH 2
typedef struct { uint32_t pc, sp, flags; uint32_t regs[16]; uint64_t insns; } Fm1Cpu;
int fm1ntt_cpu(fm1ntt_machine *m, int core, Fm1Cpu *out);                                   /* core 0 or 1; 0 when there is none */
int fm1ntt_region(fm1ntt_machine *m, int region, uint32_t *base, size_t *size);              /* its chip address and size */
size_t fm1ntt_read_mem(fm1ntt_machine *m, int region, size_t offset, uint8_t *out, size_t len); /* reads no peripheral */
int fm1ntt_disasm(fm1ntt_machine *m, uint32_t addr, int n, char *out, size_t cap);           /* up to n instructions from addr, a line each ("ADDR  HEX  FORM"); the lines written */
uint32_t fm1ntt_step(fm1ntt_machine *m, uint32_t n, int stop_core, uint32_t stop_addr, int *hit); /* up to n (<= 1,000,000) instructions one at a time, stopping where core stop_core's pc reaches stop_addr (stop_core < 0: never); the ones run */
void fm1ntt_break_set(fm1ntt_machine *m, int core, uint32_t addr);                         /* the breakpoint (core < 0 clears it): while set the machine runs an instruction at a time; kept across a reset */
int fm1ntt_break_get(fm1ntt_machine *m, int *core, uint32_t *addr);                       /* 1 and where when one is set */
int fm1ntt_break_hit(fm1ntt_machine *m);                                                    /* 1 when it was reached: the machine waits there, silent */
void fm1ntt_break_resume(fm1ntt_machine *m);                                                /* go on from it (one instruction off it first) */
int fm1ntt_poke_ram(fm1ntt_machine *m, size_t offset, uint8_t value);                       /* one byte of RAM (only RAM); 1 when written */
size_t fm1ntt_console(fm1ntt_machine *m, uint8_t *out, size_t cap);                         /* the last bytes the firmware wrote */
void fm1ntt_midi_stats(fm1ntt_machine *m, uint64_t *queued, uint64_t *dropped);
void fm1ntt_reset(fm1ntt_machine *m);                                                       /* power-on again, same firmware */
size_t fm1ntt_flash_size(void);                                                             /* 1 MiB */
size_t fm1ntt_flash_save(fm1ntt_machine *m, uint8_t *out, size_t cap);                      /* bytes copied, 0 if cap is too small */
uint32_t fm1ntt_flash_revision(fm1ntt_machine *m);                                           /* changes whenever the flash does (a firmware saved a setting); compare for a change, not an order */
int fm1ntt_flash_restore(fm1ntt_machine *m, const uint8_t *bytes, size_t len);              /* resets, then restores; 0 ok, -1 */
int fm1ntt_jit_on(fm1ntt_machine *m);
void fm1ntt_jit_profile(fm1ntt_machine *m, int on);                                        /* count JIT entries and compiled instructions (before the first run; slows it) */
size_t fm1ntt_jit_report(fm1ntt_machine *m, char *out, size_t cap);                         /* one line of JSON about the JIT; its length, 0 if cap is too small */
const char *fm1ntt_board(fm1ntt_machine *m);                                                /* "Fm1", "Smk37", "" for a raw image */
size_t fm1ntt_bench_image(uint8_t *out, size_t cap);                                       /* the benchmark workload: load it with fm1ntt_load_raw at FM1_ENTRY_FELUCCA */
size_t fm1ntt_bench_add_image(uint8_t *out, size_t cap);                                   /* the second workload (register additions), loaded the same way */
void fm1ntt_loop_skip(fm1ntt_machine *m, int on);                                           /* the core's loop skip, on by default: off for the benchmark loops (a pure loop is skipped outright) */
uint32_t fm1ntt_bench_version(void);                                                        /* bump = reports are not comparable */
int fm1ntt_jit_available(void);                                                            /* 1 when the build's CPU supports the native JIT */
uint32_t fm1ntt_clock_mhz(void);                                                            /* 240: instructions a second real time needs */
/* The standard audition (core/src/audition.rs): four notes on the jack, no wall clock, so a firmware gives the same result on any computer. verdict: 0 Pass, 1 Silent, 2 Blank, 3 Halted. */
typedef struct { int verdict; uint32_t colours; int32_t peak; uint32_t emulated_ms; uint32_t size; uint32_t png_len; double rms_db; double active; char sha256[65]; } fm1ntt_audition_result;
int fm1ntt_audition(const uint8_t *data, size_t len, fm1ntt_audition_result *out, uint8_t *png, size_t png_cap);   /* 0, or -1 and fm1ntt_error; the PNG is copied only when png_cap holds png_len */
/* The sound engines (core/src/capi_sound.rs): fm6 (a DX7 voice from the keys) and the sampler. All mono 16-bit; null-safe; a render of more than 1 << 20 frames returns 0. */
typedef struct Fm6Handle fm1ntt_fm6;
typedef struct SamplerHandle fm1ntt_sampler;
typedef struct KitHandle fm1ntt_kit;
size_t fm1ntt_factory_voices(uint8_t *out, size_t max);                                             /* the built-in voices (128 bytes each), at most max; the count */
size_t fm1ntt_package_voices(const uint8_t *pkg, size_t len, uint8_t *out, size_t max);    /* the packed DX7 voices (128 bytes each) in a .fwsc's banks, at most max; the count */
fm1ntt_fm6 *fm1ntt_fm6_new(double sample_rate, const uint8_t *voice128);                    /* a packed DX7 voice (128 bytes) or NULL for a plain sine; NULL on failure */
void fm1ntt_fm6_free(fm1ntt_fm6 *h);
int fm1ntt_fm6_set_voice_sysex(fm1ntt_fm6 *h, const uint8_t *bytes, size_t len);           /* a 163-byte DX7 single-voice dump; 0 ok, -1 */
size_t fm1ntt_syx_voices(const uint8_t *bytes, size_t len, uint8_t *out, size_t max);     /* the packed voices of a .syx file's DX7 bulk and single-voice dumps (at most max, 128 bytes each); the count */
void fm1ntt_fm6_set_model(fm1ntt_fm6 *h, int output, int pot, int tuning, int dtun);       /* output 0 msfa 1 Felucca 2 stock (pot 0..1023); tuning 0 msfa 1 Felucca (dtun) 2 stock */
void fm1ntt_fm6_note_on(fm1ntt_fm6 *h, int note, int velocity);
void fm1ntt_fm6_note_off(fm1ntt_fm6 *h, int note);
void fm1ntt_fm6_pitch_bend(fm1ntt_fm6 *h, int value);                                      /* 0..16383, 8192 centre */
void fm1ntt_fm6_all_off(fm1ntt_fm6 *h);
size_t fm1ntt_fm6_render(fm1ntt_fm6 *h, int16_t *out, size_t frames);
size_t fm1ntt_fm6_sounding(const fm1ntt_fm6 *h);
fm1ntt_sampler *fm1ntt_sampler_new(const uint8_t *wav, size_t len, double out_rate, int root); /* a WAV (PCM or IMA ADPCM) played from the keys; NULL on failure */
void fm1ntt_sampler_free(fm1ntt_sampler *h);
void fm1ntt_sampler_note_on(fm1ntt_sampler *h, int note, int velocity);
void fm1ntt_sampler_note_off(fm1ntt_sampler *h, int note);
void fm1ntt_sampler_all_off(fm1ntt_sampler *h);
size_t fm1ntt_sampler_render(fm1ntt_sampler *h, int16_t *out, size_t frames);
fm1ntt_kit *fm1ntt_kit_new(double out_rate, double ceiling);                                /* a drum map; ceiling is the peak limit as a fraction of full scale, 0 for none (X0X: 0.4) */
void fm1ntt_kit_free(fm1ntt_kit *h);
int fm1ntt_kit_add_wav(fm1ntt_kit *h, int note, const uint8_t *wav, size_t len, const uint8_t *chokes, size_t n_chokes); /* 0 ok, -1; striking the note cuts the notes in chokes */
void fm1ntt_kit_note_on(fm1ntt_kit *h, int note, int velocity);
void fm1ntt_kit_all_off(fm1ntt_kit *h);
size_t fm1ntt_kit_render(fm1ntt_kit *h, int16_t *out, size_t frames);
#endif

/* The instrument host (core/src/capi_inst.rs, docs/PORTING.md): a package (.fm1i text) played, edited and written back. Null-safe; failures say why in fm1ntt_error. */
typedef struct InstHandle fm1ntt_inst;
typedef int64_t (*fm1ntt_read_fn)(void *user, const char *name, uint8_t *buf, size_t cap);   /* a sample file for the loader: cap 0 asks the size; -1 when unreadable */
fm1ntt_inst *fm1ntt_inst_load(const uint8_t *text, size_t len, double rate, fm1ntt_read_fn read, void *user);   /* NULL when not a package, the licence is off the allowlist, or the engine cannot be built */
fm1ntt_inst *fm1ntt_inst_factory(double rate);                                              /* the built-in voices */
void fm1ntt_inst_free(fm1ntt_inst *h);
int fm1ntt_package_tier(const uint8_t *text, size_t len);                                   /* 0 permissive (MIT app ok), 1 copyleft (the Pack only; never the MIT app or a Mac App Store build), -1 not a package */
size_t fm1ntt_inst_text(const fm1ntt_inst *h, int which, char *out, size_t cap);            /* 0 name, 1 kind, 2 licence, 3 verification note ("" = unverified), 4 voice name (fm6), 5 the UI check's note; the full length */
void fm1ntt_inst_midi(fm1ntt_inst *h, const uint8_t *bytes, size_t len);                    /* raw MIDI bytes: notes, controllers through the package's map, bend, program change */
void fm1ntt_inst_note_on(fm1ntt_inst *h, int note, int velocity);
void fm1ntt_inst_note_off(fm1ntt_inst *h, int note);
void fm1ntt_inst_all_off(fm1ntt_inst *h);
size_t fm1ntt_inst_sounding(const fm1ntt_inst *h);
size_t fm1ntt_inst_render_stereo(fm1ntt_inst *h, int16_t *out, size_t frames);              /* interleaved; frames written, 0 for more than 1 << 20 */
size_t fm1ntt_inst_render(fm1ntt_inst *h, int16_t *out, size_t frames);                     /* mono */
size_t fm1ntt_inst_voice_count(const fm1ntt_inst *h);
size_t fm1ntt_inst_program(const fm1ntt_inst *h);
void fm1ntt_inst_set_program(fm1ntt_inst *h, size_t program);
size_t fm1ntt_inst_param_count(const fm1ntt_inst *h);
int fm1ntt_inst_param(const fm1ntt_inst *h, size_t index, int32_t info[4], char *name, size_t cap);   /* info = { id, min, max, default }; 0 ok, -1 out of range */
int32_t fm1ntt_inst_get(const fm1ntt_inst *h, int id);                                      /* INT32_MIN when there is no such parameter */
int fm1ntt_inst_set(fm1ntt_inst *h, int id, int value);                                     /* clamped to the range; 0 ok, -1 */
typedef struct fm1ntt_evq fm1ntt_evq;                                                       /* a lock-free queue of timestamped MIDI, one pushing thread to the audio thread */
fm1ntt_evq *fm1ntt_evq_new(size_t capacity);                                                /* 16 to 65536 messages */
void fm1ntt_evq_free(fm1ntt_evq *q);
int fm1ntt_evq_push(const fm1ntt_evq *q, uint64_t ts_us, const uint8_t *bytes, size_t len);  /* 1 to 3 bytes, stamped on the host's monotonic microsecond clock; 0 queued, -1 refused (counted) */
int fm1ntt_evq_push_key(const fm1ntt_evq *q, uint64_t ts_us, int id, int down);               /* the machine's inputs through the same queue, in the same order: a key 0-40, */
int fm1ntt_evq_push_encoder(const fm1ntt_evq *q, uint64_t ts_us, int enc, int clicks);      /* an encoder 0-6, */
int fm1ntt_evq_push_pot(const fm1ntt_evq *q, uint64_t ts_us, int value);                    /* the pot 0-1023; each 0 queued, -1 refused */
void fm1ntt_apply_events(fm1ntt_machine *m, const fm1ntt_evq *q);                           /* everything waiting into the machine at once, without running it (paused) */
size_t fm1ntt_evq_len(const fm1ntt_evq *q);
uint64_t fm1ntt_evq_dropped(const fm1ntt_evq *q);
size_t fm1ntt_render_events(fm1ntt_machine *m, const fm1ntt_evq *q, uint64_t now_us, int16_t *out, size_t frames, uint32_t max_insns);   /* fm1ntt_render, with the queue's MIDI bytes put into the jack at their own frames */
size_t fm1ntt_inst_render_events(fm1ntt_inst *h, const fm1ntt_evq *q, uint64_t now_us, int16_t *out, size_t frames);   /* mono; applies each message at its own frame; no lock shared with the pusher */
size_t fm1ntt_fm6_render_events(fm1ntt_fm6 *h, const fm1ntt_evq *q, uint64_t now_us, int16_t *out, size_t frames);    /* the same for the fm6 preview: note on and off, CC 120 and 123 */
size_t fm1ntt_inst_arp_count(const fm1ntt_inst *h);                                        /* the arpeggiator's parameters (core/src/arp.rs): the same four calls */
int fm1ntt_inst_arp_param(const fm1ntt_inst *h, size_t index, int32_t info[4], char *name, size_t cap);
int32_t fm1ntt_inst_arp_get(const fm1ntt_inst *h, int id);
int fm1ntt_inst_arp_set(fm1ntt_inst *h, int id, int value);                                 /* off releases the held note */
/* The package's UI model (core/src/ui.rs): pages, the page shown as a display list, controls (buttons and encoders) and the state it binds. State indices are ui::STATE_NAMES:
 * 0 title 1 key 2 scale 3 bpm 4 mood 5 beat 6 bar 7 progress 8 playing 9 level0 10 level1 11 pattern0 (only key, scale and mood are set by hand; the rest are derived) */
typedef struct { int kind, x, y, w, h, size; uint32_t color; char text[65]; } fm1ntt_ui_op;   /* kind 0 rect (x y w h), 1 disc (centre x y, radius w), 2 text (x y, scale size); color 0xRRGGBB */
size_t fm1ntt_inst_ui_pages(const fm1ntt_inst *h);                                          /* 0: the package has no UI */
int fm1ntt_inst_ui_page(const fm1ntt_inst *h);                                              /* the page shown, -1 for none */
int fm1ntt_inst_ui_set_page(fm1ntt_inst *h, size_t i);
size_t fm1ntt_inst_ui_page_title(const fm1ntt_inst *h, size_t i, char *out, size_t cap);
size_t fm1ntt_inst_ui_draw(const fm1ntt_inst *h, fm1ntt_ui_op *ops, size_t cap);            /* the page shown in paint order; the number written */
size_t fm1ntt_inst_ui_raster(const fm1ntt_inst *h, uint32_t *out, size_t cap);              /* 240 x 240 of 0x00RRGGBB, text as solid cells; cap at least 57600 */
size_t fm1ntt_inst_ui_control_count(const fm1ntt_inst *h);
int fm1ntt_inst_ui_control(const fm1ntt_inst *h, size_t i, int32_t info[4], char *name, size_t cap);   /* 1 encoder, 0 button, -1 none; info {page or -1, min, max, current} */
int fm1ntt_inst_ui_press(fm1ntt_inst *h, size_t i, int clicks);                             /* press a button or turn an encoder: its page opens, its binding steps; 1 changed, 0 not, -1 none */
int fm1ntt_inst_ui_publish(fm1ntt_inst *h, size_t name, int value);                         /* 0 ok (key, scale, mood), -1 derived */
int32_t fm1ntt_inst_ui_state(const fm1ntt_inst *h, size_t name, int *ok);
size_t fm1ntt_inst_global_count(const fm1ntt_inst *h);                                     /* the global settings (core/src/globals.rs): MIDI channel, effect channel, bend range, fixed velocity, mono; the same four calls */
int fm1ntt_inst_global_param(const fm1ntt_inst *h, size_t index, int32_t info[4], char *name, size_t cap);
int32_t fm1ntt_inst_global_get(const fm1ntt_inst *h, int id);
int fm1ntt_inst_global_set(fm1ntt_inst *h, int id, int value);                             /* the bend range reaches the engine at once; mono on or off lets go of every note */
int fm1ntt_inst_fx_on(const fm1ntt_inst *h, size_t index);                                 /* 1 in the chain, 0 switched out by a stock effect controller (CC 0, 4, 8, 12, 16, 20), -1 no such effect */
int fm1ntt_inst_fx_move(fm1ntt_inst *h, size_t from, size_t to);                           /* reorder the effect chain (the controller map follows); 0 ok, -1 out of range */
size_t fm1ntt_inst_bank_count(const fm1ntt_inst *h);                                       /* banks of 32 voices the instrument's voices fill */
size_t fm1ntt_inst_bank(const fm1ntt_inst *h);                                             /* the bank the program is in */
int fm1ntt_inst_bank_set(fm1ntt_inst *h, size_t bank);                                     /* same slot in another bank; 0 ok, -1 no such bank */
int fm1ntt_inst_bank_name(const fm1ntt_inst *h, size_t bank, char *out, size_t cap);       /* a package's name for it, else "BANK n" */
size_t fm1ntt_inst_seq_count(const fm1ntt_inst *h, size_t group);                           /* the step sequencer (core/src/seq.rs): group 0 its settings, 1 the pattern being edited */
int fm1ntt_inst_seq_param(const fm1ntt_inst *h, size_t group, size_t index, int32_t info[4], char *name, size_t cap);
int32_t fm1ntt_inst_seq_get(const fm1ntt_inst *h, int id);
int fm1ntt_inst_seq_set(fm1ntt_inst *h, int id, int value);                                 /* starting it stops the arpeggiator */
size_t fm1ntt_inst_fx_count(const fm1ntt_inst *h);                                          /* the effects in order, and each one's name and parameters as the engine's */
size_t fm1ntt_inst_fx_name(const fm1ntt_inst *h, size_t index, char *out, size_t cap);
size_t fm1ntt_inst_fx_param_count(const fm1ntt_inst *h, size_t fx);
int fm1ntt_inst_fx_param(const fm1ntt_inst *h, size_t fx, size_t index, int32_t info[4], char *name, size_t cap);
int32_t fm1ntt_inst_fx_get(const fm1ntt_inst *h, size_t fx, int id);
int fm1ntt_inst_fx_set(fm1ntt_inst *h, size_t fx, int id, int value);
size_t fm1ntt_inst_to_package(const fm1ntt_inst *h, const char *source, uint8_t *out, size_t cap);   /* the instrument, edits included, as package text; the full length */
void fm1ntt_sha256_hex(const uint8_t *data, size_t len, char out[65]);
/* The fm1tastik.json reader (core/src/capi_catalog.rs, docs/FM1TASTIK-JSON.md): the host supplies the bytes (the app has no network fetch yet). A null parse says why in fm1ntt_error. */
typedef struct CatalogHandle fm1ntt_catalog;
fm1ntt_catalog *fm1ntt_catalog_parse(const uint8_t *data, size_t len);                      /* UTF-8, at most 64 KiB */
void fm1ntt_catalog_free(fm1ntt_catalog *h);
size_t fm1ntt_catalog_count(const fm1ntt_catalog *h);                                       /* entries it may show: 0 when the author set listed: false */
size_t fm1ntt_catalog_text(const fm1ntt_catalog *h, size_t entry, int which, char *out, size_t cap);   /* which: 0 id 1 name 2 summary 3 description 4 author 5 homepage 6 source 7 SPDX 8 categories 9 tags; the full length */
int fm1ntt_catalog_tier(const fm1ntt_catalog *h, size_t entry);                              /* 0 permissive, 1 copyleft (the Pack's), -1 not on the allowlist */
size_t fm1ntt_catalog_release_count(const fm1ntt_catalog *h, size_t entry);
int fm1ntt_catalog_latest(const fm1ntt_catalog *h, size_t entry);                            /* the newest release not deprecated, or -1 */
size_t fm1ntt_catalog_release_text(const fm1ntt_catalog *h, size_t entry, size_t release, int which, char *out, size_t cap);   /* 0 version 1 date 2 url 3 page 4 preview url 5 sha256 6 format 7 notes */
uint64_t fm1ntt_catalog_release_size(const fm1ntt_catalog *h, size_t entry, size_t release);
int fm1ntt_catalog_matches(const fm1ntt_catalog *h, size_t entry, size_t release, const uint8_t *data, size_t len);   /* 1 when data is that release's file (size and SHA-256) */
