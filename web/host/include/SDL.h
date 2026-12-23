/* FM1-NTT web platform: the part of this header the host (host/fm1ntt.c) uses, implemented in web/host/platform.c. MIT. */
#ifndef FM1NTT_WEB_SDL_H
#define FM1NTT_WEB_SDL_H
/* The SDL2 calls the host makes, for one Worker and no threads: the canvas goes to the page, events come from it, the page asks for sound a buffer at a time
 * (web/host/web.c). Names, values and structures are SDL2's where the host reads them; nothing here is SDL's code. */
#include <stddef.h>
#include <stdint.h>
typedef uint8_t Uint8; typedef uint16_t Uint16; typedef uint32_t Uint32; typedef uint64_t Uint64; typedef int16_t Sint16; typedef int32_t Sint32;
typedef enum { SDL_FALSE, SDL_TRUE } SDL_bool;
typedef Sint32 SDL_Keycode;
typedef Sint32 SDL_JoystickID;
#define SDLK_SCANCODE(x) ((x) | (1 << 30))
enum { SDLK_UNKNOWN = 0, SDLK_BACKSPACE = 8, SDLK_TAB = 9, SDLK_RETURN = 13, SDLK_ESCAPE = 27, SDLK_SPACE = 32, SDLK_MINUS = '-', SDLK_EQUALS = '=', SDLK_LEFTBRACKET = '[',
       SDLK_BACKSLASH = 92, SDLK_RIGHTBRACKET = ']', SDLK_BACKQUOTE = '`', SDLK_a = 'a', SDLK_h = 'h', SDLK_k = 'k', SDLK_o = 'o', SDLK_p = 'p', SDLK_q = 'q', SDLK_s = 's',
       SDLK_t = 't', SDLK_z = 'z', SDLK_F1 = SDLK_SCANCODE(58), SDLK_F2, SDLK_F3, SDLK_F4, SDLK_F5, SDLK_F6, SDLK_F7, SDLK_F8, SDLK_F9, SDLK_F10, SDLK_F11, SDLK_F12,
       SDLK_PAUSE = SDLK_SCANCODE(72), SDLK_HOME = SDLK_SCANCODE(74), SDLK_PAGEUP, SDLK_DELETE = 127, SDLK_END = SDLK_SCANCODE(77), SDLK_PAGEDOWN, SDLK_RIGHT, SDLK_LEFT, SDLK_DOWN,
       SDLK_UP, SDLK_KP_ENTER = SDLK_SCANCODE(88) };
enum { SDL_QUIT = 0x100, SDL_WINDOWEVENT = 0x200, SDL_KEYDOWN = 0x300, SDL_KEYUP, SDL_JOYAXISMOTION = 0x600, SDL_JOYHATMOTION = 0x602, SDL_JOYBUTTONDOWN = 0x603, SDL_JOYBUTTONUP,
       SDL_JOYDEVICEADDED, SDL_JOYDEVICEREMOVED, SDL_USEREVENT = 0x8000 };
typedef struct { Uint32 type; Uint8 state, repeat; struct { int scancode; SDL_Keycode sym; Uint16 mod; } keysym; } SDL_KeyboardEvent;
typedef struct { Uint32 type; SDL_JoystickID which; Uint8 button, state; } SDL_JoyButtonEvent;
typedef struct { Uint32 type; SDL_JoystickID which; Uint8 axis; Sint16 value; } SDL_JoyAxisEvent;
typedef struct { Uint32 type; SDL_JoystickID which; Uint8 hat, value; } SDL_JoyHatEvent;
typedef struct { Uint32 type; Sint32 code; void *data1, *data2; } SDL_UserEvent;
typedef union { Uint32 type; SDL_KeyboardEvent key; SDL_JoyButtonEvent jbutton; SDL_JoyAxisEvent jaxis; SDL_JoyHatEvent jhat; SDL_UserEvent user; } SDL_Event;
int SDL_PollEvent(SDL_Event *e);
int SDL_PushEvent(SDL_Event *e);
int SDL_WaitEventTimeout(SDL_Event *e, int ms);
static inline void SDL_PumpEvents(void) {}
static inline Uint32 SDL_RegisterEvents(int n) { (void)n; return SDL_USEREVENT; }
const char *SDL_GetKeyName(SDL_Keycode k);

enum { SDL_INIT_TIMER = 1, SDL_INIT_AUDIO = 0x10, SDL_INIT_VIDEO = 0x20, SDL_INIT_JOYSTICK = 0x200 };
static inline int SDL_Init(Uint32 f) { (void)f; return 0; }
static inline int SDL_InitSubSystem(Uint32 f) { (void)f; return 0; }
static inline void SDL_QuitSubSystem(Uint32 f) { (void)f; }
static inline void SDL_Quit(void) {}
static inline const char *SDL_GetError(void) { return "not in a browser"; }
Uint32 SDL_GetTicks(void);
Uint64 SDL_GetPerformanceCounter(void);
static inline Uint64 SDL_GetPerformanceFrequency(void) { return 1000000; }
void SDL_Delay(Uint32 ms);
void SDL_free(void *p);
char *SDL_GetBasePath(void);
static inline SDL_bool SDL_SetHint(const char *n, const char *v) { (void)n; (void)v; return SDL_TRUE; }
#define SDL_HINT_RENDER_SCALE_QUALITY "SDL_RENDER_SCALE_QUALITY"
#define SDL_zero(x) __builtin_memset(&(x), 0, sizeof(x))

/* one thread: the locks are nothing, and a thread runs to its end where it is made (the jobs of host/report.h draw their own progress through SDL_RenderPresent) */
typedef struct { int value; } SDL_atomic_t;
typedef int SDL_SpinLock;
static inline int SDL_AtomicGet(SDL_atomic_t *a) { return a->value; }
static inline int SDL_AtomicSet(SDL_atomic_t *a, int v) { int o = a->value; a->value = v; return o; }
static inline int SDL_AtomicAdd(SDL_atomic_t *a, int v) { int o = a->value; a->value = (int)((unsigned)o + (unsigned)v); return o; }
static inline void SDL_AtomicLock(SDL_SpinLock *l) { (void)l; }
static inline void SDL_AtomicUnlock(SDL_SpinLock *l) { (void)l; }
#define SDL_MemoryBarrierAcquire() ((void)0)
#define SDL_MemoryBarrierRelease() ((void)0)
typedef struct SDL_mutex { int unused; } SDL_mutex;
typedef struct SDL_sem { int n; } SDL_sem;
typedef struct SDL_Thread { int rc; } SDL_Thread;
typedef int (*SDL_ThreadFunction)(void *);
SDL_mutex *SDL_CreateMutex(void);
void SDL_DestroyMutex(SDL_mutex *m);
static inline int SDL_LockMutex(SDL_mutex *m) { (void)m; return 0; }
static inline int SDL_UnlockMutex(SDL_mutex *m) { (void)m; return 0; }
SDL_sem *SDL_CreateSemaphore(Uint32 n);
void SDL_DestroySemaphore(SDL_sem *s);
static inline int SDL_SemPost(SDL_sem *s) { s->n++; return 0; }
static inline int SDL_SemWaitTimeout(SDL_sem *s, Uint32 ms) { (void)ms; if (s->n > 0) { s->n--; return 0; } return 1; }
static inline Uint32 SDL_SemValue(SDL_sem *s) { return (Uint32)s->n; }
SDL_Thread *SDL_CreateThread(SDL_ThreadFunction f, const char *name, void *ud);
void SDL_WaitThread(SDL_Thread *t, int *rc);
enum { SDL_THREAD_PRIORITY_HIGH = 2 };
static inline int SDL_SetThreadPriority(int p) { (void)p; return -1; }

/* sound: the page asks for a buffer (web_audio), which runs the callback */
typedef Uint32 SDL_AudioDeviceID;
typedef void (*SDL_AudioCallback)(void *, Uint8 *, int);
#define AUDIO_S16SYS 0x8010
typedef struct { int freq; Uint16 format; Uint8 channels, silence; Uint16 samples; Uint32 size; SDL_AudioCallback callback; void *userdata; } SDL_AudioSpec;
SDL_AudioDeviceID SDL_OpenAudioDevice(const char *name, int cap, const SDL_AudioSpec *want, SDL_AudioSpec *got, int allow);
void SDL_CloseAudioDevice(SDL_AudioDeviceID d);
void SDL_PauseAudioDevice(SDL_AudioDeviceID d, int on);
static inline void SDL_LockAudioDevice(SDL_AudioDeviceID d) { (void)d; }
static inline void SDL_UnlockAudioDevice(SDL_AudioDeviceID d) { (void)d; }
static inline const char *SDL_GetCurrentAudioDriver(void) { return "webaudio"; }

/* the window: one texture, the page scales it by whole device pixels */
typedef struct { int x, y, w, h; } SDL_Rect;
typedef struct SDL_Window { int unused; } SDL_Window;
typedef struct SDL_Renderer { int unused; } SDL_Renderer;
typedef struct SDL_Texture { int unused; } SDL_Texture;
typedef struct SDL_Surface { const Uint8 *px; int w, h, pitch; } SDL_Surface;
enum { SDL_WINDOWPOS_UNDEFINED = 0, SDL_WINDOW_RESIZABLE = 0x20, SDL_TEXTUREACCESS_STREAMING = 1, SDL_PIXELFORMAT_ARGB8888 = 0x16362004 };
static inline const char *SDL_GetCurrentVideoDriver(void) { return "web"; }
static inline int SDL_GetDisplayUsableBounds(int i, SDL_Rect *r) { (void)i; (void)r; return -1; }
SDL_Window *SDL_CreateWindow(const char *t, int x, int y, int w, int h, Uint32 f);
SDL_Renderer *SDL_CreateRenderer(SDL_Window *w, int i, Uint32 f);
SDL_Texture *SDL_CreateTexture(SDL_Renderer *r, Uint32 fmt, int access, int w, int h);
static inline void SDL_DestroyTexture(SDL_Texture *t) { (void)t; }
int SDL_UpdateTexture(SDL_Texture *t, const SDL_Rect *r, const void *px, int pitch);
static inline int SDL_RenderClear(SDL_Renderer *r) { (void)r; return 0; }
static inline int SDL_RenderCopy(SDL_Renderer *r, SDL_Texture *t, const SDL_Rect *s, const SDL_Rect *d) { (void)r; (void)t; (void)s; (void)d; return 0; }
void SDL_RenderPresent(SDL_Renderer *r);
static inline int SDL_RenderSetLogicalSize(SDL_Renderer *r, int w, int h) { (void)r; (void)w; (void)h; return 0; }
static inline int SDL_RenderSetIntegerScale(SDL_Renderer *r, SDL_bool on) { (void)r; (void)on; return 0; }
static inline void SDL_EnableScreenSaver(void) {}
static inline void SDL_DisableScreenSaver(void) {}
SDL_Surface *SDL_CreateRGBSurfaceFrom(void *px, int w, int h, int depth, int pitch, Uint32 r, Uint32 g, Uint32 b, Uint32 a);
int SDL_SaveBMP(SDL_Surface *s, const char *path);
void SDL_FreeSurface(SDL_Surface *s);

/* pads: the page's Gamepad API, mapped to the R36S's raw button numbers before it gets here (web/public/app.js) */
typedef struct SDL_Joystick { int unused; } SDL_Joystick;
int SDL_NumJoysticks(void);
const char *SDL_JoystickNameForIndex(int i);
SDL_Joystick *SDL_JoystickOpen(int i);
SDL_Joystick *SDL_JoystickFromInstanceID(SDL_JoystickID i);
Uint8 SDL_JoystickGetButton(SDL_Joystick *j, int b);
typedef struct { Uint8 data[16]; } SDL_JoystickGUID;
static inline SDL_JoystickGUID SDL_JoystickGetDeviceGUID(int i) { (void)i; return (SDL_JoystickGUID){{0}}; }
static inline void SDL_JoystickGetGUIDString(SDL_JoystickGUID g, char *s, int n) { (void)g; if (n > 0) s[0] = 0; }
static inline int SDL_JoystickNumButtons(SDL_Joystick *j) { (void)j; return 17; }
static inline int SDL_JoystickNumAxes(SDL_Joystick *j) { (void)j; return 4; }
static inline int SDL_JoystickNumHats(SDL_Joystick *j) { (void)j; return 0; }
static inline void SDL_JoystickClose(SDL_Joystick *j) { (void)j; }
static inline Uint32 SDL_WasInit(Uint32 f) { return f; }
static inline int SDL_GetNumAudioDevices(int cap) { (void)cap; return 1; }
static inline const char *SDL_GetAudioDeviceName(int i, int cap) { (void)i; (void)cap; return "the browser's sound"; }
typedef struct { Uint8 major, minor, patch; } SDL_version;
static inline void SDL_GetVersion(SDL_version *v) { v->major = v->minor = v->patch = 0; }   /* no SDL here: the report prints 0.0.0 */
#endif
