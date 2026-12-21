/* fpvhost.dll / libfpvhost.so: runs libfpv for LarpFPV.
 *
 * The Larp loader or the PengVIn mod calls fpvhost_start() once. That starts one thread
 * of our own, which owns everything libfpv: it initialises libfpv, creates and removes the drone
 * when the in-game mod asks, ticks it 1000 times a second (camera_hz) and writes the drone's camera
 * straight into the game's script camera object. The game draws whatever that object holds at
 * its next frame, so the picture lags the simulation by at most ~1 ms plus the game's own frame,
 * and no game code ever runs on our thread (game code expects the game's own threads).
 *
 * The in-game mod (a Z-ROX mod, game thread, ~30 calls a second) talks to us only through the
 * FpvBridge struct below: plain memory, no calls. Its Rust twin is in mod/src/bridge.rs.
 */
#ifdef _WIN32
#include <winsock2.h>
#include <windows.h>
#include <shellapi.h>
#include <mmreg.h>
#define HOST_API __declspec(dllexport)
#else
#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include "linux/platform.h"
#endif
#include <immintrin.h>
#include <math.h>
#include <stdarg.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <wchar.h>

#include "libfpv.h"
#include "analog.h"
#include "santa_voice.h"

#define BRIDGE_MAGIC 0x56504C46u /* "FLPV" */
#define BRIDGE_VERSION 16u
/* The release this is (tools/package.ps1 checks it against the Cargo.toml versions). */
#define FPVHOST_VERSION "0.15.0"
/* F4 opens libfpv's own settings window (ui.c) in place of the mod's menu. */
#define LIBFPV_MENU 1
#define MAX_SIGNAL_LINES 320  /* FPV_VIDEO_MAX_LINES */
#define SIGNAL_BYTES 5
#define MAX_PLANES 48
#define MAX_OPTIONS 20
#define OSD_CELLS (FPV_OSD_ROWS * FPV_OSD_COLS)

/* A surface one of the game's line probes hit: valid as a flat disc of `radius` around `point`
 * (probes are a few tens of degrees apart, so a hit stands for the area around it). */
typedef struct WorldPlane {
    float point[3];
    float normal[3];   /* unit, facing where the probe came from */
    float radius;
    uint32_t object;   /* 0 the map or nothing with physics, else an id of the moving thing hit */
    float origin[3];   /* with object: where that thing is, game world, m */
    float velocity[3]; /* with object: how fast it moves, m/s, game world axes */
    float rotation[4]; /* with object: its rotation, quaternion x, y, z, w (identity when unknown) */
    float angular[3];  /* with object: how fast it turns, rad/s, game world axes (0 when unknown) */
} WorldPlane;

/* Published under world_seq. The position belongs to the last draw and seconds
 * is the game interval from that draw to the one about to be rendered. */
typedef struct CameraStep {
    float last_lens[3], velocity[3], forward[3];
    float fov, seconds;
} CameraStep;

enum { CMD_NONE = 0, CMD_SPAWN = 1, CMD_DESPAWN = 2, CMD_FLIP = 3, CMD_PARK = 4, CMD_RESUME = 5 };
/* PARKED: the drone is disarmed on idle sticks, silent and with no camera, and falls to rest
 * where it was; CMD_RESUME gives the pilot's radio back and flies on from there. */
enum { STATE_STARTING = 0, STATE_READY = 1, STATE_FLYING = 2, STATE_PARKED = 3, STATE_FAILED = -1 };

typedef struct ProjectedProps {
    float prop_tan;           /* tan of half the camera's vertical field of view */
    float prop_radius;        /* the prop disc's radius */
    uint32_t prop_blades;
    uint32_t prop_ducted;     /* a whoop: ducts around the props, no arms */
    float prop_axes[9];       /* the drone's right, forward and up axes */
    float prop_center[3];     /* the frame's centre */
    float prop_hubs[16];      /* per motor: hub x, y, z, and rpm (+ turns from right toward forward) */
    uint32_t prop_broken;     /* a bit per motor whose prop is broken */
} ProjectedProps;

typedef struct ReplayTrack {
    uint32_t mode, flags;
    float at[3], rotation[4], lens[3], speed, volts, altitude, rate;
    uint32_t whoop;
    ProjectedProps props;
} ReplayTrack;

typedef struct FpvBridge {
    uint32_t magic, version;
    /* mod -> host: fill the command fields, then increment `request`. */
    volatile LONG request;
    volatile LONG done;       /* host: the last request handled */
    uint32_t command;         /* CMD_* */
    float spawn[3];           /* game coords, where the bottom of the frame rests */
    float heading;            /* radians about +Z, 0 = facing +Y */
    float ground;             /* height of the flat test ground */
    /* The script camera object to write (0 = none). The mod sets it to 0, then waits while
     * `writing` is 1, before it lets the game destroy the camera. */
    volatile int64_t camera;
    volatile LONG writing;
    /* host -> mod */
    volatile LONG state;      /* STATE_* */
    volatile LONG writes;     /* camera writes so far */
    float position[3];
    float speed_kmh;
    uint32_t armed;
    char message[160];
    float velocity[3];        /* host -> mod, game units / s */
    /* mod -> host, the world around the drone as the game's line probes found it. The mod makes
     * `world_seq` odd while it writes and even when done; the host copies only a whole set. */
    volatile LONG world_seq;
    float water;              /* water surface height under the drone, if has_water */
    uint32_t has_water;
    uint32_t plane_count;
    /* The game runs: the mod's clock (QPC ms, low 32 bits, never 0) at its last tick; 0 while
     * the game is paused. A stale value means the mod stopped running (paused scripts). */
    volatile uint32_t game_alive;
    uint64_t world_us;        /* the mod's QPC clock (us) when it probed the planes */
    WorldPlane planes[MAX_PLANES];
    /* host -> mod, for the OSD */
    float cell_voltage;       /* average per cell, under load */
    float throttle;           /* average motor command 0..1 */
    /* mod -> host, the menu: fill opt_index and opt_delta (+1 next value, -1 previous, 0 the
     * row's action), then increment opt_request. */
    volatile LONG opt_request;
    volatile LONG opt_done;
    int32_t opt_index;
    int32_t opt_delta;
    /* host -> mod, the menu's rows. menu_seq is odd while the host writes them. */
    volatile LONG menu_seq;
    uint32_t opt_count;
    int32_t opt_values[MAX_OPTIONS];
    char opt_labels[MAX_OPTIONS][24];
    char opt_texts[MAX_OPTIONS][40];
    char configurator[64];    /* "ws://localhost:5761", or "" when the server is off */
    /* host -> mod, Betaflight's OSD as character codes of its font; odd while written. */
    volatile LONG osd_seq;
    uint32_t osd_rows;
    uint8_t osd[OSD_CELLS];
    /* mod -> host: the character's feet, for hearing the drone from the character. */
    float pilot[3];
    uint32_t pilot_valid;
    uint32_t flags;           /* host -> mod: fpv_drone_flags of the last frame */
    float video_noise;        /* host -> mod: the analog link's noise, 0 perfect .. 1 unwatchable */
    /* host -> mod, the analog signal of the last field, per line (libfpv's video feed); odd
     * while written. video_lines: SIGNAL_BYTES per line, see publish_signal. */
    volatile LONG video_seq;
    uint32_t video_line_count;   /* lines in video_lines: the picture's, then the blanking */
    uint32_t video_picture_lines;
    float video_roll;            /* 0 locked, else the fraction of the frame the picture rolled */
    uint8_t video_lines[MAX_SIGNAL_LINES * SIGNAL_BYTES];
    /* host -> mod: bit 0 libfpv's settings window is open (it has the mouse and keyboard), bit 1 F1
     * is its key (ui.c). */
    volatile uint32_t overlay_open;
    /* host -> mod, the drone's own props, motors and arms as the onboard camera sees them
     * (publish_props); odd while written. Camera space: x right, y up, z forward, metres. */
    volatile LONG props_seq;
    uint32_t prop_count;      /* 4, or 0: nothing to draw */
    float prop_tan;           /* tan of half the camera's vertical field of view */
    float prop_radius;        /* the prop disc's radius */
    uint32_t prop_blades;
    uint32_t prop_ducted;     /* a whoop: ducts around the props, no arms */
    float prop_axes[9];       /* the drone's right, forward and up axes */
    float prop_center[3];     /* the frame's centre */
    float prop_hubs[16];      /* per motor: hub x, y, z, and rpm (+ turns from right toward forward) */
    uint32_t prop_broken;     /* a bit per motor whose prop is broken */
    float rotation[4];        /* host -> mod: the drone's attitude, quaternion x, y, z, w (with `position`) */
    uint32_t drone_model;     /* host -> mod: larpfpv.ini drone_model: 0 none, 1 the game's drone prop */
    uint32_t view;            /* mod -> host: 0 the drone's camera, 1 the game's own camera (F1 outside view) */
    /* mod -> host: the game's mean wind while wind_valid (m/s, the way the air moves; mod: wind.rs) */
    float wind[3];
    uint32_t wind_valid;
    /* UTF-8 directory passed to libfpv. Set once before publishing the bridge.
     * The game-side preset check must follow local_profile and the shared-path fallback. */
    char data_dir[780]; /* fixed ABI even when native paths may be longer */
    CameraStep camera_step;
    volatile LONG hazard_seq; /* recent contact or fast rotation between game ticks */
    volatile LONG track_seq;  /* recorded visuals only, odd during publication */
    ReplayTrack track;
} FpvBridge;

_Static_assert(sizeof(WorldPlane) == 84, "bridge layout");
_Static_assert(offsetof(WorldPlane, rotation) == 56, "bridge layout");
_Static_assert(offsetof(WorldPlane, angular) == 72, "bridge layout");
_Static_assert(offsetof(FpvBridge, camera) == 40, "bridge layout");
_Static_assert(offsetof(FpvBridge, writing) == 48, "bridge layout");
_Static_assert(offsetof(FpvBridge, message) == 80, "bridge layout");
_Static_assert(offsetof(FpvBridge, world_seq) == 252, "bridge layout");
_Static_assert(offsetof(FpvBridge, world_us) == 272, "bridge layout");
_Static_assert(offsetof(FpvBridge, planes) == 280, "bridge layout");
_Static_assert(offsetof(FpvBridge, opt_request) == 4320, "bridge layout");
_Static_assert(offsetof(FpvBridge, opt_values) == 4344, "bridge layout");
_Static_assert(offsetof(FpvBridge, opt_labels) == 4424, "bridge layout");
_Static_assert(offsetof(FpvBridge, opt_texts) == 4904, "bridge layout");
_Static_assert(offsetof(FpvBridge, configurator) == 5704, "bridge layout");
_Static_assert(offsetof(FpvBridge, osd_seq) == 5768, "bridge layout");
_Static_assert(offsetof(FpvBridge, osd) == 5776, "bridge layout");
_Static_assert(offsetof(FpvBridge, pilot) == 6256, "bridge layout");
_Static_assert(offsetof(FpvBridge, video_seq) == 6280, "bridge layout");
_Static_assert(offsetof(FpvBridge, video_lines) == 6296, "bridge layout");
_Static_assert(offsetof(FpvBridge, overlay_open) == 6296 + MAX_SIGNAL_LINES * SIGNAL_BYTES, "bridge layout");
_Static_assert(offsetof(FpvBridge, props_seq) == 6296 + MAX_SIGNAL_LINES * SIGNAL_BYTES + 4, "bridge layout");
_Static_assert(offsetof(FpvBridge, prop_hubs) == 6296 + MAX_SIGNAL_LINES * SIGNAL_BYTES + 76, "bridge layout");
_Static_assert(offsetof(FpvBridge, rotation) == 6296 + MAX_SIGNAL_LINES * SIGNAL_BYTES + 144, "bridge layout");
_Static_assert(offsetof(FpvBridge, view) == 6296 + MAX_SIGNAL_LINES * SIGNAL_BYTES + 164, "bridge layout");
_Static_assert(offsetof(FpvBridge, wind) == 6296 + MAX_SIGNAL_LINES * SIGNAL_BYTES + 168, "bridge layout");
_Static_assert(offsetof(FpvBridge, data_dir) == 6296 + MAX_SIGNAL_LINES * SIGNAL_BYTES + 184, "bridge layout");
_Static_assert(sizeof(CameraStep) == 44, "camera step layout");
_Static_assert(offsetof(FpvBridge, camera_step) == 8860, "bridge layout");
_Static_assert(sizeof(ProjectedProps) == 132, "props layout");
_Static_assert(offsetof(FpvBridge, prop_broken) - offsetof(FpvBridge, prop_tan) + 4 == sizeof(ProjectedProps), "live props");
_Static_assert(offsetof(FpvBridge, hazard_seq) == 8904, "bridge layout");
_Static_assert(offsetof(FpvBridge, track) == 8912 && sizeof(ReplayTrack) == 200, "track layout");
_Static_assert(sizeof(FpvBridge) == 9112, "bridge layout");

/* Script camera object fields (game build 1.0.2.1, from SET_CAM_COORD / SET_CAM_ROT /
 * SET_CAM_FOV): a 3x4 matrix of 16-byte rows. */
enum { CAM_RIGHT = 0x20, CAM_FORWARD = 0x30, CAM_UP = 0x40, CAM_POS = 0x50, CAM_FOV = 0x70 };
/* Positions are stored as a remainder inside a 32 m sector plus the sector index (two int16s
 * in the w lane), exactly as the game's own setter does it. */
static const float SECTOR = 32.0f;
/* Per second: v' = -k v under water (the player asked for twice the first 0.6). */
static const float WATER_DRAG = 1.2f;
/* Surfaces count as this much proud of where the probe found them, for the drone's collision
 * (larpfpv.ini surface_margin_mm, 0 to 100). It was 60 mm, there to keep the camera out of walls,
 * and it made every gap 12 cm narrower than it is: the drone could not get through windows and
 * doors it fits through. The camera is now kept out of walls on its own (CAMERA_CLEARANCE). */
static float g_surface_margin = 0.02f;
/* The camera drawn on screen stays at least this far in front of any surface near it: the game's
 * collision mesh sits a little inside what it draws, and the lens sits at the drone's front. Only
 * the view moves, a few centimetres; the drone's collision does not. */
static const float CAMERA_CLEARANCE = 0.07f;
/* libfpv material slot for moving things: a 49 g whoop on a car must grip and stay, not slide or
 * hop off as on map surfaces (libfpv's default 0.55 friction, 0.2 restitution). Larger quads catch
 * more of the wind over a moving car on their props and frame and slid back off the roof, so they
 * grip harder (riding_grip(), larpfpv.ini riding_grip in percent of that extra, default 100). */
#define MOVING_MATERIAL 1
static const float MOVING_FRICTION = 0.9f, MOVING_RESTITUTION = 0.0f;
static int g_riding_grip = 100;
/* Camera writes a second while flying (larpfpv.ini camera_hz, 100 to 2000). Scheduled on a fixed
 * clock, so each game frame finds a write of nearly the same age (the old "2 ms after the work"
 * wait gave about 400 a second, 0 to 2.5 ms old). */
static int g_camera_hz = 1000;

static FpvBridge g_bridge;
static FILE *g_log;
static fpv_drone *g_drone;
static int g_parked; /* the drone is parked (STATE_PARKED): idle sticks, silent, not drawn into any camera */
static float g_ground;
static int g_wait_for_world;
static LONG g_before_stop;

/* Called from libfpv's threads too: one fputs per line keeps lines whole. */
static void logf_(const char *fmt, ...) {
    if (!g_log) return;
    char line[1024];
#ifdef _WIN32
    SYSTEMTIME t;
    GetLocalTime(&t);
    int n = snprintf(line, sizeof line, "[%02d:%02d:%02d.%03d] ", t.wHour, t.wMinute, t.wSecond, t.wMilliseconds);
#else
    struct timespec now;
    struct tm t;
    clock_gettime(CLOCK_REALTIME, &now);
    localtime_r(&now.tv_sec, &t);
    int n = snprintf(line, sizeof line, "[%02d:%02d:%02d.%03ld] ", t.tm_hour, t.tm_min, t.tm_sec, now.tv_nsec / 1000000);
#endif
    va_list ap;
    va_start(ap, fmt);
    vsnprintf(line + n, sizeof line - n - 1, fmt, ap);
    va_end(ap);
    strcat(line, "\n");
    fputs(line, g_log);
    fflush(g_log);
}

static void set_message(const char *text) {
    strncpy(g_bridge.message, text, sizeof g_bridge.message - 1);
    g_bridge.message[sizeof g_bridge.message - 1] = 0;
}

static void on_libfpv_log(void *user, fpv_log_level level, const char *message) {
    (void)user;
    logf_("libfpv[%d] %s", (int)level, message);
}

/* The host thread's copy of the world the mod last published (g_base, probed at g_world_us), and
 * the same moved on with each moving thing's velocity to now (g_planes: what the rays see). */
static WorldPlane g_base[MAX_PLANES];
static uint32_t g_base_count;
static uint64_t g_world_us;
static CameraStep g_camera_step;
static WorldPlane g_planes[MAX_PLANES];
static uint32_t g_plane_count;
static int g_have_world;   /* the mod has published at least one set since the spawn */
static float g_water;
static int g_has_water;
static uint32_t g_world_sets;
/* larpfpv.ini moving_surfaces = 1 (the default): moving things carry and knock the drone (no button); 0 keeps
 * them solid but still, as before: their planes come in as object 0 (no pose, no grip material). */
static int g_moving_surfaces;

static float dot3(const float a[3], const float b[3]) {
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
}

static double qpc_us(void);

/* How far each moving thing turned up from where the last set, moved on at its speed, put it:
 * the jump a drone riding it feels at each new set. Logged once a second while something moves. */
static void check_prediction(const WorldPlane *next, uint32_t n, uint64_t next_us) {
    static double next_log;
    static float worst, sum;
    static uint32_t count;
    static uint64_t min_gap = UINT64_MAX, max_gap;
    if (g_have_world && next_us > g_world_us) {
        uint64_t gap = next_us - g_world_us;
        float dt = (float)gap * 1e-6f;
        for (uint32_t i = 0; i < n; i++) {
            if (!next[i].object) continue;
            for (uint32_t j = 0; j < g_base_count; j++) {
                const WorldPlane *o = &g_base[j];
                if (o->object != next[i].object) continue;
                float e[3];
                for (int k = 0; k < 3; k++) e[k] = next[i].origin[k] - (o->origin[k] + o->velocity[k] * dt);
                float err = sqrtf(dot3(e, e));
                if (err > worst) worst = err;
                sum += err;
                count++;
                if (gap < min_gap) min_gap = gap;
                if (gap > max_gap) max_gap = gap;
                break;
            }
        }
    }
    double now = qpc_us();
    if (count && now >= next_log) {
        logf_("moving prediction: %u samples, error mean %.1f cm max %.1f cm, sets %.0f-%.0f ms apart", count,
              100.0f * sum / (float)count, 100.0f * worst, min_gap * 1e-3, max_gap * 1e-3);
        next_log = now + 1e6;
        worst = sum = 0.0f;
        count = 0;
        min_gap = UINT64_MAX;
        max_gap = 0;
    }
}

/* Moving things' jumps, smoothed out: each new set puts a moving thing a few centimetres from
 * where the last set, carried on at its speed, had it (up to 15 cm on a bus at 43 km/h), and the
 * drone riding it felt every jump as a knock backwards. The difference is kept as an offset that
 * fades over SMOOTH_S, so the roof moves on without a step. A jump over SMOOTH_MAX is a real one
 * (a crash, a teleport) and is taken at once. */
#define MAX_TRACKED 16
static const float SMOOTH_S = 0.12f, SMOOTH_MAX = 0.4f;
typedef struct Smooth {
    uint32_t object;
    float offset[3];   /* added to the thing's planes, fading from g_world_us */
} Smooth;
static Smooth g_smooth[MAX_TRACKED];
static uint32_t g_smooth_count;

static const float *smooth_offset(uint32_t object) {
    for (uint32_t i = 0; i < g_smooth_count; i++)
        if (g_smooth[i].object == object) return g_smooth[i].offset;
    return NULL;
}

static void smooth_jumps(const WorldPlane *next, uint32_t n, uint64_t next_us) {
    float dt = (float)(next_us - g_world_us) * 1e-6f;
    float fade = expf(-dt / SMOOTH_S);
    Smooth out[MAX_TRACKED];
    uint32_t count = 0;
    for (uint32_t i = 0; i < n && count < MAX_TRACKED; i++) {
        uint32_t id = next[i].object;
        if (!id) continue;
        int seen = 0;
        for (uint32_t k = 0; k < count; k++) seen |= out[k].object == id;
        if (seen) continue;
        for (uint32_t j = 0; j < g_base_count; j++) {
            const WorldPlane *o = &g_base[j];
            if (o->object != id) continue;
            const float *was = smooth_offset(id);
            float c[3], len2 = 0.0f;
            for (int k = 0; k < 3; k++) {
                /* where the drone saw it (old prediction plus its fading offset) less where the new set puts it */
                float shown = o->origin[k] + o->velocity[k] * dt + (was ? was[k] * fade : 0.0f);
                c[k] = shown - next[i].origin[k];
                len2 += c[k] * c[k];
            }
            if (len2 < SMOOTH_MAX * SMOOTH_MAX) {
                out[count].object = id;
                memcpy(out[count].offset, c, sizeof c);
                count++;
            }
            break;
        }
    }
    memcpy(g_smooth, out, count * sizeof(Smooth));
    g_smooth_count = count;
}

/* A moving thing right by the drone that a new set leaves out (a probe the game refused, or the
 * drone's centre inside its shell, where line probes cannot see it) keeps its last planes, carried
 * on at its speed, for up to HOLD_S: a car the drone sits on does not vanish from under it for a
 * tick. Returns the new count. */
static const float HOLD_NEAR = 1.0f;
static const double HOLD_S = 0.2;
static uint32_t hold_missing(WorldPlane *next, uint32_t n, uint64_t next_us) {
    static struct { uint32_t object; uint64_t since; } held[MAX_TRACKED];
    static uint32_t held_count, logged;
    float drone[3];
    memcpy(drone, (const void *)g_bridge.position, sizeof drone);
    float dt = (float)(next_us - g_world_us) * 1e-6f;
    uint32_t keep = 0;
    for (uint32_t h = 0; h < held_count; h++) {
        int back = 0;
        for (uint32_t i = 0; i < n; i++) back |= next[i].object == held[h].object;
        if (!back) held[keep++] = held[h];
    }
    held_count = keep;
    for (uint32_t j = 0; j < g_base_count && n < MAX_PLANES; j++) {
        const WorldPlane *o = &g_base[j];
        if (!o->object) continue;
        int present = 0;
        for (uint32_t i = 0; i < n; i++) present |= next[i].object == o->object;
        if (present) continue;
        float d[3] = {o->point[0] + o->velocity[0] * dt - drone[0], o->point[1] + o->velocity[1] * dt - drone[1],
                      o->point[2] + o->velocity[2] * dt - drone[2]};
        uint32_t h = 0;
        while (h < held_count && held[h].object != o->object) h++;
        if (h == held_count) {
            /* only a thing that was right by the drone starts a hold */
            if (dot3(d, d) > HOLD_NEAR * HOLD_NEAR || held_count >= MAX_TRACKED) continue;
            held[held_count].object = o->object;
            held[held_count].since = g_world_us;
            held_count++;
            if (logged++ < 50) logf_("moving object %u left out by the probes next to the drone: kept for up to %.0f ms", o->object, HOLD_S * 1e3);
        }
        if ((double)(next_us - held[h].since) * 1e-6 > HOLD_S) continue;
        /* every plane of it the last set had, moved on to the new set's time */
        for (uint32_t k = j; k < g_base_count && n < MAX_PLANES; k++) {
            if (g_base[k].object != o->object) continue;
            WorldPlane p = g_base[k];
            for (int c = 0; c < 3; c++) {
                p.point[c] += p.velocity[c] * dt;
                p.origin[c] += p.velocity[c] * dt;
            }
            next[n++] = p;
        }
    }
    return n;
}

/* Copies the mod's latest set of planes if it is whole (not mid-write). */
static void read_world(void) {
    LONG s1 = g_bridge.world_seq;
    if (s1 & 1) return;
    MemoryBarrier();
    uint32_t n = g_bridge.plane_count;
    if (n > MAX_PLANES) n = MAX_PLANES;
    static WorldPlane copy[MAX_PLANES];
    memcpy(copy, (const void *)g_bridge.planes, n * sizeof(WorldPlane));
    float water = g_bridge.water;
    int has_water = g_bridge.has_water != 0;
    uint64_t world_us = g_bridge.world_us;
    CameraStep step = g_bridge.camera_step;
    MemoryBarrier();
    if (g_bridge.world_seq != s1 || s1 == 0) return;
    static LONG last;
    if (s1 == last && g_have_world) return;
    last = s1;
    if (!g_moving_surfaces)
        for (uint32_t i = 0; i < n; i++) copy[i].object = 0;
    check_prediction(copy, n, world_us);
    if (g_have_world && world_us > g_world_us) {
        n = hold_missing(copy, n, world_us);
        smooth_jumps(copy, n, world_us);
    }
    memcpy(g_base, copy, n * sizeof(WorldPlane));
    g_base_count = n;
    g_world_us = world_us;
    g_camera_step = step;
    g_water = water;
    g_has_water = has_water;
    g_have_world = 1;
    g_world_sets++;
}

/* Rotates v by the unit quaternion q (x, y, z, w). */
static void rotate(const float q[4], const float v[3], float out[3]) {
    float tx = 2.0f * (q[1] * v[2] - q[2] * v[1]);
    float ty = 2.0f * (q[2] * v[0] - q[0] * v[2]);
    float tz = 2.0f * (q[0] * v[1] - q[1] * v[0]);
    out[0] = v[0] + q[3] * tx + (q[1] * tz - q[2] * ty);
    out[1] = v[1] + q[3] * ty + (q[2] * tx - q[0] * tz);
    out[2] = v[2] + q[3] * tz + (q[0] * ty - q[1] * tx);
}

/* The mod probes once a game tick (about 33 ms); libfpv casts every 2 ms. Moving things' discs go on
 * at their velocity, and turn about their origin at their turn rate, so libfpv sees them on a smooth
 * path and fits their real speed and spin (and turns a drone riding them). Capped at 0.1 s so a
 * paused or stalled game does not run them away. */
static void advance_world(double now_us) {
    double age = (now_us - (double)g_world_us) * 1e-6;
    float a = (float)(age < 0.0 ? 0.0 : age > 0.1 ? 0.1 : age);
    memcpy(g_planes, g_base, g_base_count * sizeof(WorldPlane));
    g_plane_count = g_base_count;
    float fade = expf(-(float)(age < 0.0 ? 0.0 : age) / SMOOTH_S);
    for (uint32_t i = 0; i < g_plane_count; i++) {
        WorldPlane *p = &g_planes[i];
        if (!p->object) continue;
        const float *off = smooth_offset(p->object);
        for (int k = 0; k < 3; k++) {
            float o = off ? off[k] * fade : 0.0f;
            p->point[k] += p->velocity[k] * a + o;
            p->origin[k] += p->velocity[k] * a + o;
        }
        float w = sqrtf(dot3(p->angular, p->angular));
        if (w <= 0.0f) continue;
        /* dq turns by angular * a; the disc turns about the origin, the pose becomes dq * rotation. */
        float h = 0.5f * w * a, s = sinf(h) / w;
        float dq[4] = {p->angular[0] * s, p->angular[1] * s, p->angular[2] * s, cosf(h)};
        float rel[3] = {p->point[0] - p->origin[0], p->point[1] - p->origin[1], p->point[2] - p->origin[2]}, r[3], n[3];
        rotate(dq, rel, r);
        rotate(dq, p->normal, n);
        for (int k = 0; k < 3; k++) p->point[k] = p->origin[k] + r[k];
        memcpy(p->normal, n, sizeof n);
        const float *q = p->rotation;
        float m[4] = {dq[3] * q[0] + dq[0] * q[3] + dq[1] * q[2] - dq[2] * q[1],
                      dq[3] * q[1] - dq[0] * q[2] + dq[1] * q[3] + dq[2] * q[0],
                      dq[3] * q[2] + dq[0] * q[1] - dq[1] * q[0] + dq[2] * q[3],
                      dq[3] * q[3] - dq[0] * q[0] - dq[1] * q[1] - dq[2] * q[2]};
        float l = sqrtf(m[0] * m[0] + m[1] * m[1] + m[2] * m[2] + m[3] * m[3]);
        if (l > 0.5f)
            for (int k = 0; k < 4; k++) p->rotation[k] = m[k] / l;
    }
}

static double qpc_us(void) {
#ifdef _WIN32
    LARGE_INTEGER c, f;
    QueryPerformanceCounter(&c);
    QueryPerformanceFrequency(&f);
    return (double)c.QuadPart * 1e6 / (double)f.QuadPart;
#else
    return (double)monotonic_us();
#endif
}

/* libfpv's rays, answered from the planes: the nearest disc the ray enters within max_distance.
 * Before the mod's first set arrives, a flat floor at the spawn ground keeps the drone up.
 * Fills hit and returns the plane's index; -1 for the floor or no hit (a miss leaves hit untouched). */
static int cast(const float o[3], const float d[3], float max_distance, fpv_raycast_hit *hit) {
    float best = max_distance;
    int index = -1;
    const float *normal = NULL;
    static const float up[3] = {0.0f, 0.0f, 1.0f};
    uint32_t object = 0;
    if (!g_have_world) {
        if (d[2] < -1e-4f) {
            float t = (o[2] - g_ground) / -d[2];
            if (t < 0.0f) t = 0.0f;
            if (t <= best) {
                best = t;
                normal = up;
            }
        }
    }
    for (uint32_t i = 0; i < g_plane_count; i++) {
        const WorldPlane *p = &g_planes[i];
        float facing = dot3(d, p->normal);
        if (facing > -1e-4f) continue; /* the ray runs along it or away from it */
        float rel[3] = {o[0] - p->point[0], o[1] - p->point[1], o[2] - p->point[2]};
        /* Surfaces count as a little proud of where the probe found them: the game's collision
         * mesh sits a little inside what it draws (g_surface_margin). */
        float height = dot3(rel, p->normal) - g_surface_margin;
        if (height < -0.5f) continue; /* well behind it: the other side of that surface */
        float t = height > 0.0f ? height / -facing : 0.0f;
        if (t > best) continue;
        float q[3] = {rel[0] + d[0] * t, rel[1] + d[1] * t, rel[2] + d[2] * t};
        if (dot3(q, q) > p->radius * p->radius) continue;
        best = t;
        normal = p->normal;
        object = p->object;
        index = (int)i;
    }
    if (!normal) return -1;
    hit->distance = best;
    memcpy(hit->normal, normal, sizeof hit->normal);
    hit->material = object ? MOVING_MATERIAL : 0;
    hit->object_id = object;
    return index;
}

/* The same, with the pose of a moving thing hit, so libfpv rides its planes along with it. */
static int raycast_ex(void *user, const float o[3], const float d[3], float max_distance, fpv_raycast_hit_ex *hx) {
    (void)user;
    hx->hit.distance = -1.0f;
    int i = cast(o, d, max_distance, &hx->hit);
    if (hx->hit.distance < 0.0f) return 0;
    if (i >= 0 && g_planes[i].object && hx->struct_size >= offsetof(fpv_raycast_hit_ex, object_rotation) + 16) {
        hx->flags = FPV_RAYCAST_HIT_POSE;
        memcpy(hx->object_position, g_planes[i].origin, sizeof hx->object_position);
        static const float identity[4] = {0.0f, 0.0f, 0.0f, 1.0f};
        const float *q = g_planes[i].rotation;
        int known = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3] >= 0.25f;
        memcpy(hx->object_rotation, known ? q : identity, sizeof hx->object_rotation);
    }
    return 1;
}

/* Moves the camera position `pos` out in front of any disc it is closer to than CAMERA_CLEARANCE
 * (or a little behind), along that disc's normal. The drone itself may touch the surface now (the
 * collision margin is small); its lens must not show what lies behind it. */
static void clear_camera(float pos[3]) {
    for (int pass = 0; pass < 2; pass++) {
        for (uint32_t i = 0; i < g_plane_count; i++) {
            const WorldPlane *p = &g_planes[i];
            float rel[3] = {pos[0] - p->point[0], pos[1] - p->point[1], pos[2] - p->point[2]};
            float h = dot3(rel, p->normal);
            if (h >= CAMERA_CLEARANCE || h < -0.15f) continue;
            float onp[3] = {rel[0] - p->normal[0] * h, rel[1] - p->normal[1] * h, rel[2] - p->normal[2] * h};
            if (dot3(onp, onp) > p->radius * p->radius) continue;
            float push = CAMERA_CLEARANCE - h;
            for (int k = 0; k < 3; k++) pos[k] += p->normal[k] * push;
        }
    }
}

/* Friction on moving things for a quad with props of `prop_radius` m: 0.9 for whoops (props up to
 * 50 mm across), rising to 1.5 for 5" props and 1.8 for 7" and up. */
static float riding_grip(float prop_radius) {
    const float small = 0.025f, five = 0.0635f, seven = 0.0889f;
    float extra;
    if (!(prop_radius > small)) extra = 0.0f;
    else if (prop_radius < five) extra = 0.6f * (prop_radius - small) / (five - small);
    else if (prop_radius < seven) extra = 0.6f + 0.3f * (prop_radius - five) / (seven - five);
    else extra = 0.9f;
    return MOVING_FRICTION + extra * (float)g_riding_grip * 0.01f;
}

/* Sets the moving things' material for the quad flying now, when its props' size changes. */
static void update_riding_grip(const fpv_frame *f) {
    static float set_for = -1.0f;
    if (f->struct_size < offsetof(fpv_frame, prop_radius) + sizeof f->prop_radius) return;
    float r = f->prop_radius;
    if (!(r > 0.0f) || fabsf(r - set_for) < 0.001f) return;
    set_for = r;
    fpv_material grip = {MOVING_RESTITUTION, riding_grip(r), 0};
    fpv_result res = fpv_material_set(MOVING_MATERIAL, &grip);
    logf_("riding grip %.2f for %.0f mm props: %s", grip.friction, r * 2000.0f, res == FPV_OK ? "ok" : fpv_last_error());
}

/* Water is not solid: under the surface the drone is held back by a light drag (about 30 %
 * off its top speed at 0.6, doubled since) that never stops it flying. No prop damage, by the player's choice. */
static void apply_water(const fpv_frame *f, float dt) {
    static int was_in;
    if (!g_has_water || dt <= 0.0f || dt > 0.1f) {
        was_in = 0;
        return;
    }
    int in = f->position[2] < g_water;
    if (in != was_in) {
        logf_("drone %s the water (surface %.2f, drone %.2f)", in ? "went into" : "came out of", g_water, f->position[2]);
        was_in = in;
    }
    if (in) {
        float k = 1.0f - expf(-WATER_DRAG * dt);
        float dv[3] = {-f->velocity[0] * k, -f->velocity[1] * k, -f->velocity[2] * k};
        fpv_drone_push(g_drone, dv, 0);
    }
}

static void store_row(uintptr_t cam, int offset, const float v[3]) {
    float *p = (float *)(cam + offset);
    __m128 row = _mm_set_ps(p[3], v[2], v[1], v[0]); /* keep the game's w */
    _mm_store_ps(p, row);
}

static void store_position(uintptr_t cam, const float pos[3]) {
    float out[4];
    int16_t sector[2];
    for (int i = 0; i < 2; i++) {
        float s = truncf(pos[i] * (1.0f / SECTOR));
        sector[i] = (int16_t)s;
        out[i] = pos[i] - s * SECTOR;
    }
    out[2] = pos[2];
    memcpy(&out[3], sector, 4);
    _mm_store_ps((float *)(cam + CAM_POS), _mm_loadu_ps(out));
}

static int finite3(const float v[3]) {
    return isfinite(v[0]) && isfinite(v[1]) && isfinite(v[2]);
}

#include "camera_step.h"

/* The game's wind, as the mod reads it (its mean over a few seconds): libfpv flies the drone in
 * it and adds the gusts, the stronger wind higher up and the lee of what the probes found. The
 * player enables it or scales it in libfpv's window (Fly > Wind), which shows it before a
 * flight too. Without it (another game build): still air, as before. */
static float g_wind[3]; /* what libfpv was given last */
static int g_have_wind = -1;

static void apply_wind(void) {
    float w[3];
    memcpy(w, (const void *)g_bridge.wind, sizeof w);
    int have = g_bridge.wind_valid && finite3(w);
    if (!have) memset(w, 0, sizeof w);
    if (have == g_have_wind && fabsf(w[0] - g_wind[0]) + fabsf(w[1] - g_wind[1]) <= 0.02f) return;
    fpv_wind wind;
    fpv_wind_defaults(&wind);
    wind.velocity[0] = w[0];
    wind.velocity[1] = w[1];
    fpv_result r = fpv_wind_set(have ? &wind : NULL);
    if (have != g_have_wind)
        logf_("wind: %s: %s", have ? "the game's, from the mod" : "none from the game (still air)", r == FPV_OK ? "ok" : fpv_last_error());
    g_have_wind = have;
    memcpy(g_wind, w, sizeof g_wind);
}

/* Now and then in a flight: what the game gives and what the drone gets of it. */
static void log_wind(const fpv_frame *f) {
    if (g_have_wind != 1) return;
    float from = atan2f(-g_wind[0], -g_wind[1]) * 57.29578f;
    logf_("wind: the game's %.1f m/s from %.0f deg (0 north, 90 east); at the drone %.1f m/s", sqrtf(g_wind[0] * g_wind[0] + g_wind[1] * g_wind[1]),
          from < 0.0f ? from + 360.0f : from, sqrtf(f->wind[0] * f->wind[0] + f->wind[1] * f->wind[1] + f->wind[2] * f->wind[2]));
}

/* Writes the drone camera into the game's camera object, unless the mod has let go of it. Every
 * read of the object, its vtable too, happens while `writing` is 1: the mod waits for 0 before it
 * lets the game destroy the camera. */
static void write_camera(const fpv_camera *c) {
    static uintptr_t vtable, vtable_for;
    InterlockedExchange(&g_bridge.writing, 1);
#ifdef _WIN32
    uintptr_t cam = (uintptr_t)InterlockedCompareExchange64((volatile LONG64 *)&g_bridge.camera, 0, 0);
#else
    uintptr_t cam = (uintptr_t)__atomic_load_n(&g_bridge.camera, __ATOMIC_SEQ_CST);
    if (cam & 15u) cam = 0; /* aligned SSE rows only */
#endif
    int changed = cam != vtable_for;
    if (changed) {
        /* Remember what the object is, so a camera the game reused for something else is never
         * written. */
        vtable_for = cam;
        vtable = cam ? *(volatile uintptr_t *)cam : 0;
    }
    if (cam && *(volatile uintptr_t *)cam == vtable && finite3(c->position) && finite3(c->forward)) {
        store_row(cam, CAM_RIGHT, c->right);
        store_row(cam, CAM_FORWARD, c->forward);
        store_row(cam, CAM_UP, c->up);
        store_position(cam, c->position);
        float fov = c->fov_y_degrees;
        if (fov < 1.0f) fov = 1.0f;
        if (fov > 150.0f) fov = 150.0f;
        *(volatile float *)(cam + CAM_FOV) = fov;
        InterlockedIncrement(&g_bridge.writes);
    }
    InterlockedExchange(&g_bridge.writing, 0);
    if (changed) logf_("camera object %#llx (vtable %#llx)", (unsigned long long)cam, (unsigned long long)vtable);
}

/* Motor sound: libfpv mixes it. We feed waveOut or PengVIn 48 kHz stereo float in 10 ms
 * buffers (about 80 ms queued, so a busy moment in the game doesn't starve the device).
 * Silence when no drone flies. */
enum { AUDIO_RATE = 48000, AUDIO_FRAMES = 480, AUDIO_BUFFERS = 8 };
static volatile LONG g_sleigh_audio;
#define MOTOR_HEADROOM 0.4f

/* "Sound tone: Soft" (the default): a gentle high shelf that turns down the motors' whine and
 * the harsh top of their buzz. Two one-pole low-passes at about 3.2 kHz; what lies above them
 * is kept at 30%, so the sound is calmer but not muffled. */
static volatile LONG g_soft_tone = 1;

typedef struct Shaper {
    float a[2], b[2]; /* the shelf's two low-passes, per channel */
    float power;      /* loudness follower (mean square) */
    float peak;       /* loudest RMS since the last report */
} Shaper;

/* Top end: a gentle compressor that only touches the loudest sound (small quads like the
 * Air65 at full throttle). Above COMP_LEVEL (RMS) the rise is cut to a quarter, and the highs
 * are turned down further in step, since that's where it screams. Hover and cruising sit below
 * it and are left alone. */
#define COMP_LEVEL 0.20f
#define COMP_RATIO 4.0f

static void shape(float *s, int frames, Shaper *st, int soft) {
    const float k = 0.342f;      /* 1 - exp(-2*pi*3200/48000) */
    const float attack = 1.04e-3f;  /* about 20 ms */
    const float release = 5.2e-5f;  /* about 400 ms */
    for (int f = 0; f < frames; f++) {
        float l = s[f * 2], r = s[f * 2 + 1];
        float p = 0.5f * (l * l + r * r);
        st->power += (p > st->power ? attack : release) * (p - st->power);
        float rms = sqrtf(st->power);
        if (rms > st->peak) st->peak = rms;
        float gain = rms > COMP_LEVEL ? powf(COMP_LEVEL / rms, 1.0f - 1.0f / COMP_RATIO) : 1.0f;
        float keep = (soft ? 0.30f : 1.0f) * gain; /* share of the highs left */
        for (int c = 0; c < 2; c++) {
            float x = s[f * 2 + c];
            st->a[c] += k * (x - st->a[c]);
            st->b[c] += k * (st->a[c] - st->b[c]);
            s[f * 2 + c] = (st->b[c] + keep * (x - st->b[c])) * gain;
        }
    }
}

#ifdef _WIN32
static DWORD WINAPI audio_thread(void *arg) {
    (void)arg;
    int sounds = santa_voice_load();
    if (sounds != SANTA_CLIPS) logf_("sleigh: loaded %d of %d sounds", sounds, SANTA_CLIPS);
    if (fpv_audio_configure(AUDIO_RATE, 2) != FPV_OK) {
        logf_("audio: libfpv refused 48 kHz stereo: %s", fpv_last_error());
        return 0;
    }
    WAVEFORMATEX fmt = {0};
    fmt.wFormatTag = WAVE_FORMAT_IEEE_FLOAT;
    fmt.nChannels = 2;
    fmt.nSamplesPerSec = AUDIO_RATE;
    fmt.wBitsPerSample = 32;
    fmt.nBlockAlign = 8;
    fmt.nAvgBytesPerSec = AUDIO_RATE * 8;
    HANDLE ev = CreateEventW(NULL, FALSE, FALSE, NULL);
    HWAVEOUT out;
    MMRESULT r = waveOutOpen(&out, WAVE_MAPPER, &fmt, (DWORD_PTR)ev, 0, CALLBACK_EVENT);
    if (r != MMSYSERR_NOERROR) {
        logf_("audio: waveOutOpen failed (%u)", r);
        return 0;
    }
    static float samples[AUDIO_BUFFERS][AUDIO_FRAMES * 2];
    static WAVEHDR hdr[AUDIO_BUFFERS];
    for (int i = 0; i < AUDIO_BUFFERS; i++) {
        hdr[i].lpData = (LPSTR)samples[i];
        hdr[i].dwBufferLength = sizeof samples[i];
        waveOutPrepareHeader(out, &hdr[i], sizeof hdr[i]);
        hdr[i].dwFlags |= WHDR_DONE;
    }
    logf_("audio: playing motor sound through the default device (%d ms queued)", AUDIO_BUFFERS * AUDIO_FRAMES * 1000 / AUDIO_RATE);
    Shaper shaper = {0};
    int primed = 0;
    unsigned dropouts = 0, low = 0;
    ULONGLONG reported = GetTickCount64();
    for (;;) {
        /* A dropout: every buffer had played out before we refilled one, so the device went
         * silent for a moment (a click or stutter). "Low": only one buffer was left. */
        int queued = 0;
        for (int i = 0; i < AUDIO_BUFFERS; i++)
            if (!(hdr[i].dwFlags & WHDR_DONE)) queued++;
        if (primed && g_drone) {
            if (queued == 0) dropouts++;
            else if (queued == 1) low++;
        }
        for (int i = 0; i < AUDIO_BUFFERS; i++) {
            if (!(hdr[i].dwFlags & WHDR_DONE)) continue;
            if (g_drone && !g_parked) {
                fpv_audio_read(samples[i], AUDIO_FRAMES);
                if (santa_read(&g_sleigh_audio)) {
                    // Keep draining the synth through a preset change, but
                    // exclude even a fading motor or skid from the sleigh.
                    memset(samples[i], 0, sizeof samples[i]);
                    santa_voice_mix(samples[i], AUDIO_FRAMES);
                } else shape(samples[i], AUDIO_FRAMES, &shaper, g_soft_tone);
            } else memset(samples[i], 0, sizeof samples[i]);
            hdr[i].dwFlags &= ~WHDR_DONE;
            waveOutWrite(out, &hdr[i], sizeof hdr[i]);
        }
        primed = 1;
        ULONGLONG t = GetTickCount64();
        if (t - reported >= 10000) {
            if (dropouts || low) logf_("audio: %u dropouts, %u near-dropouts in the last 10 s", dropouts, low);
            if (shaper.peak > 0.01f)
                logf_("audio: loudest %.3f RMS in the last 10 s (compressor above %.2f)", shaper.peak, COMP_LEVEL);
            shaper.peak = 0;
            dropouts = low = 0;
            reported = t;
        }
        WaitForSingleObject(ev, 50);
    }
}

static void start_audio(void) {
    HANDLE t = CreateThread(NULL, 0, audio_thread, NULL, 0, NULL);
    if (t) {
        SetThreadPriority(t, THREAD_PRIORITY_TIME_CRITICAL);
        CloseHandle(t);
    }
}
#else
#include "linux/audio.h"
#endif

/* ---------------------------------------------------------------------------------------------
 * Settings: the menu's options (F4 in the game), kept in <mod folder>\larpfpv.ini. libfpv keeps
 * its own copy of some of them in its settings.json too; ours is applied over it at start.
 * ------------------------------------------------------------------------------------------- */
enum {
    O_PRESET, O_VIDEO, O_ASPECT, O_OSD, O_TILT, O_FOV, O_RATES, O_THR_EXPO, O_HEAR,
    O_MOTOR_VOL, O_BEEP_VOL, O_WIND_VOL, O_TONE, O_PROPS, O_SIGNAL_LOSS, O_CONFIGURATOR, O_PHYSICS, O_PILOT_GEAR, O_WAR_MODE,
    O_NPC_REACTIONS, O_COUNT
};
_Static_assert(O_COUNT <= MAX_OPTIONS, "options");

typedef struct OptDesc {
    const char *key;
    const char *label;
    int count, def;
} OptDesc;

static const OptDesc OPTS[O_COUNT] = {
    {"preset", "Drone", 1, 0},
    {"video", "Video", 2, 0},
    {"aspect", "Aspect ratio", 2, 0},
    {"osd", "OSD", 3, 0},
    {"camera_angle", "Camera angle", 14, 0},
    {"fov", "Field of view", 10, 0},
    {"rates", "Rates", 6, 0},
    {"throttle_expo", "Throttle expo", 5, 0},
    {"hear_from", "Hear the drone from", 2, 0},
    {"motor_volume", "Motor volume", 21, 10},
    {"beep_volume", "Beep volume", 21, 1},
    {"wind_volume", "Wind noise", 21, 1},
    {"sound_tone", "Sound tone", 2, 0},
    {"props", "Props in view", 2, 0},
    {"signal_loss_off", "Analog signal loss", 2, 0},
    {"configurator", "Betaflight Configurator", 1, 0},
    {"physics", "Physics", 5, 0}, /* Classic: libfpv's own model */
    {"pilot_gear", "Pilot gear", 2, 0}, /* read by the mod at take-off and fly-on */
    {"war_mode", "War mode", 2, 0}, /* the war drone only; it explodes on vehicles and people (mod: war.rs) */
    {"npc_reactions", "NPC reactions", 2, 1},
};

static int g_opt[O_COUNT];
static uint32_t g_pending;      /* options waiting to be applied (bit per O_*) */
static ULONGLONG g_pending_at;
typedef struct Setting {
    const char *key;
    char value[128];
} Setting;

#ifdef _WIN32
static wchar_t g_ini[MAX_PATH * 2], g_custom_rates[MAX_PATH * 2];

static int setting_int(const char *key, int fallback) {
    wchar_t wkey[64];
    if (!MultiByteToWideChar(CP_UTF8, 0, key, -1, wkey, 64)) return fallback;
    return (int)GetPrivateProfileIntW(L"settings", wkey, fallback, g_ini);
}

static size_t setting_text(const char *key, char *out, size_t n) {
    wchar_t wkey[64], text[128];
    out[0] = 0;
    if (!MultiByteToWideChar(CP_UTF8, 0, key, -1, wkey, 64)) return 0;
    GetPrivateProfileStringW(L"settings", wkey, L"", text, 128, g_ini);
    if (!WideCharToMultiByte(CP_UTF8, 0, text, -1, out, (int)n, NULL, NULL)) out[0] = 0;
    return strlen(out);
}

static void settings_write(const Setting *set, size_t count) {
    for (size_t i = 0; i < count; ++i) {
        wchar_t key[64], value[128];
        if (!MultiByteToWideChar(CP_UTF8, 0, set[i].key, -1, key, 64) ||
            !MultiByteToWideChar(CP_UTF8, 0, set[i].value, -1, value, 128) ||
            !WritePrivateProfileStringW(L"settings", key, value, g_ini))
            logf_("could not save %s in larpfpv.ini (%lu)", set[i].key, GetLastError());
    }
}
#else
#include "linux/profile.h"
#endif

static void setting_save(const char *key, const char *value) {
    Setting set = {.key = key};
    snprintf(set.value, sizeof set.value, "%s", value);
    settings_write(&set, 1);
}

static int g_reactions_changed; /* preserve the TOML default until the pilot chooses */
static int g_overlay_key;       /* optional larpfpv.ini overlay_key (fpv_key, 0 = unset) */
static char g_active_preset[128];
static int g_active_preset_known;

static int is_wing_preset(const char *preset) {
    return !strcmp(preset, "tbs-chupito") || !strcmp(preset, "tbs-mojito-gt") || !strcmp(preset, "santa-sleigh");
}

static int on_wing(void) {
    return g_active_preset_known && is_wing_preset(g_active_preset);
}
static AnalogPublish analog_publish;

/* The shared libfpv setting used to default to on even when the host supplied
 * no wind. Only an explicit choice in this installation should enable it. */
static void save_wind_switch(int enabled) {
    setting_save("wind_enabled", enabled ? "1" : "0");
}

static void load_wind_switch(void) {
    int enabled = setting_int("wind_enabled", 0) == 1;
    fpv_wind_use_host_switch(enabled, save_wind_switch);
    logf_("wind simulation: %s (larpfpv.ini)", enabled ? "on" : "off");
}

#ifdef _WIN32
static void start_analog(const wchar_t *folder) {
    /* Use the packaged receiver by default. Mode 0 skips DXGI entirely. */
    int mode = setting_int("analog_gpu", 2);
    if (mode != 1 && mode != 2) return;
    wchar_t path[MAX_PATH * 2];
    if (_snwprintf(path, MAX_PATH * 2, L"%ls\\analog.dll", folder) < 0) return;
    HMODULE dll = LoadLibraryExW(path, NULL, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
    if (!dll) {
        logf_("analog: optional receiver unavailable (%lu)", GetLastError());
        return;
    }
    FARPROC proc = GetProcAddress(dll, "analog_start_v2");
    AnalogStart start = NULL;
    memcpy(&start, &proc, sizeof(start));
    /* Keep the module resident for the lifetime of the translator. */
    if (start) analog_publish = start(logf_, mode);
    else logf_("analog: incompatible receiver, reinstall the matching analog.dll");
}

#endif

static int send_analog(const fpv_frame *frame) {
    const fpv_video_feed *v = frame ? &frame->video_feed : NULL;
    static int previous;
    int on = v && g_opt[O_VIDEO] == 0 && !g_bridge.view && !(g_bridge.overlay_open & 1) &&
             g_bridge.state == STATE_FLYING && g_bridge.camera && !g_parked && !fpv_is_paused();
    if (on != previous) {
        previous = on;
        logf_("analog: %s", on ? "FPV active" : "bypass");
    }
    if (!on) { analog_publish(NULL); return 0; }
    /* F4 selects analog independently of the preset's own transmitter. */
    int pal = v->system == FPV_VIDEO_PAL;
    int valid = v->system != FPV_VIDEO_DIGITAL && v->luma_cycles >= 40 && v->luma_cycles <= 360 &&
                v->chroma_cycles >= 10 && v->chroma_cycles <= 180;
    AnalogFeed a = {pal ? 576u : 480u, valid ? v->field : (unsigned)(GetTickCount64() / 17),
                    g_opt[O_ASPECT] != 0, valid ? v->luma_cycles : 205.f, valid ? v->chroma_cycles : 52.66f,
                    valid && v->sharpening >= 0 && v->sharpening <= 1 ? v->sharpening : .55f, {0}};
    if (!g_opt[O_SIGNAL_LOSS] && valid && (v->flags & FPV_VIDEO_FEED_NOISE) &&
        v->line_count >= a.height/2 && v->line_count <= sizeof(a.link.lines)/8) {
        a.link.count = v->line_count;
        a.link.roll = v->roll;
        a.link.boost = v->chroma_boost;
        a.link.sweep = v->hue_sweep;
        memcpy(a.link.tint, v->chroma_tint, sizeof a.link.tint);
        memcpy(a.link.lines, v->lines, 8 * v->line_count);
    }
    // F4 owns the visual effect even when the shared profile disables line data.
    // Keep the close picture clean and let actual link fades exceed the range curve.
    float pilot[3];
    memcpy(pilot, g_bridge.pilot, sizeof pilot);
    if (!g_bridge.pilot_valid || !finite3(pilot)) memcpy(pilot, g_bridge.spawn, sizeof pilot);
    /* The original pilot can be across the map from today's player.
     * libfpv saved their LOS camera alongside the recorded position. */
    if ((frame->flags & FPV_DRONE_REPLAY) && finite3(frame->los_camera.position))
        memcpy(pilot, frame->los_camera.position, sizeof pilot);
    float x=frame->position[0]-pilot[0], y=frame->position[1]-pilot[1], z=frame->position[2]-pilot[2];
    float distance=sqrtf(x*x+y*y+z*z);
    if (!g_opt[O_SIGNAL_LOSS]) {
        // Start at 25 m, build to 15% by 100 m, then meet the original curve at 300 m.
        float range = distance < 100.f ? fmaxf(0.f, (distance-25.f)*.002f)
                    : distance < 300.f ? .15f + (distance-100.f)*.00113f
                    : (distance-65.f)/625.f;
        float fade=fmaxf(0.f,(frame->video.noise-.06f)/.94f);
        a.link.loss=fminf(1.f,fmaxf(range,fade));
        if (!a.link.count && a.link.loss>0) a.field=(unsigned)(GetTickCount64()/17);
    }
    static int prev_mode=-1;
    static ULONGLONG next_log;
    int mode=g_opt[O_SIGNAL_LOSS] ? 0 : a.link.count ? 2 : 1;
    ULONGLONG now=GetTickCount64();
    if (mode!=prev_mode || now>=next_log) {
        prev_mode=mode;
        next_log=now+3000;
        logf_("analog: link=%s lines=%u distance=%.0fm noise=%.3f loss=%.3f",
              mode==2 ? "native+range" : mode ? "local" : "off",a.link.count,distance,frame->video.noise,a.link.loss);
    }
    return analog_publish(&a) && mode;
}
#define RATES_CUSTOM 5
static const char *const RATE_NAMES[6] = {"Keep current", "Beginner", "Betaflight default", "Freestyle", "Racing", "Custom (CLI)"};
/* Betaflight "Actual" rates: centre sensitivity / 10, max rate / 10, expo in %. */
static const int RATE_SET[5][3] = {{0, 0, 0}, {10, 45, 30}, {7, 67, 0}, {20, 75, 50}, {25, 85, 40}};
static const char *const EXPO_NAMES[5] = {"Keep (Configurator)", "0", "0.20", "0.40", "0.60"};
static const int EXPO_SET[5] = {0, 0, 20, 40, 60};
static const char *const PHYSICS_NAMES[5] = {"Classic", "V3", "V3, gravity x1.3", "V3, gravity x1.5", "V3, gravity x1.7"};
static int g_battery_drain; /* larpfpv.ini battery_drain = 1: the pack empties, across restarts */
/* larpfpv.ini radio_only_flying (default 1): while a radio is connected, the drone listens to it
 * alone. The gamepad stays the character's: it neither flies nor flips the drone. A radio that
 * drops out failsafes; once the drone has disarmed, the gamepad flies it (from disarmed). Without a
 * radio the gamepad flies as before. (The character never gets the gamepad during a flight:
 * pad_block.rs in the mod.) */
static int g_radio_only = 1;
static const char *const DEFAULT_PRESET = "Freestyler (5\" 6S)";

static int opt_count(int i) {
    if (i == O_PRESET) {
        uint32_t n = fpv_preset_count();
        return n ? (int)n : 1;
    }
    return OPTS[i].count;
}

static const char *preset_name(int i) {
    return fpv_preset_count() ? fpv_preset_name((uint32_t)i) : NULL;
}

static void opt_text(int i, char *out, size_t n) {
    int v = g_opt[i];
    static const char *const OSD[3] = {"Betaflight", "Simple", "Off"};
    switch (i) {
    case O_PRESET: snprintf(out, n, "%s", preset_name(v) ? preset_name(v) : "default"); break;
    case O_VIDEO: snprintf(out, n, "%s", v ? "Digital" : "Analog"); break;
    case O_ASPECT: snprintf(out, n, "%s", v ? "16:9" : "4:3"); break;
    case O_OSD: snprintf(out, n, "%s", OSD[v]); break;
    case O_TILT:
        if (v == 0) snprintf(out, n, "Preset");
        else snprintf(out, n, "%d\xC2\xB0", (v - 1) * 5);
        break;
    case O_FOV:
        if (v == 0) snprintf(out, n, "Preset");
        else snprintf(out, n, "%d\xC2\xB0", 60 + v * 10);
        break;
    case O_RATES: snprintf(out, n, "%s", RATE_NAMES[v]); break;
    case O_THR_EXPO: snprintf(out, n, "%s", EXPO_NAMES[v]); break;
    case O_HEAR: snprintf(out, n, "%s", v ? "Character" : "Drone"); break;
    case O_MOTOR_VOL:
    case O_BEEP_VOL:
    case O_WIND_VOL: snprintf(out, n, "%d%%", v * 10); break;
    case O_TONE: snprintf(out, n, "%s", v ? "Natural" : "Soft"); break;
    case O_PROPS: snprintf(out, n, "%s", v ? "Off" : "On"); break;
    case O_SIGNAL_LOSS: snprintf(out, n, "%s", v ? "Off" : "On"); break;
    case O_CONFIGURATOR: snprintf(out, n, "%s", g_bridge.configurator[0] ? g_bridge.configurator : "off"); break;
    case O_PHYSICS: snprintf(out, n, "%s", PHYSICS_NAMES[v]); break;
    case O_PILOT_GEAR:
    case O_NPC_REACTIONS:
    case O_WAR_MODE: snprintf(out, n, "%s", v ? "On" : "Off"); break;
    default: out[0] = 0;
    }
}

static void publish_menu(void) {
    InterlockedIncrement(&g_bridge.menu_seq); /* odd: being written */
    MemoryBarrier();
    g_bridge.opt_count = O_COUNT;
    for (int i = 0; i < O_COUNT; i++) {
        g_bridge.opt_values[i] = g_opt[i];
        snprintf(g_bridge.opt_labels[i], sizeof g_bridge.opt_labels[i], "%s", OPTS[i].label);
        opt_text(i, g_bridge.opt_texts[i], sizeof g_bridge.opt_texts[i]);
    }
    MemoryBarrier();
    InterlockedIncrement(&g_bridge.menu_seq); /* even: whole */
}

static void cli(const char *commands) {
    char *out = NULL;
    fpv_result r = fpv_cli_exec(commands, &out);
    char first[80];
    snprintf(first, sizeof first, "%s", commands);
    char *nl = strchr(first, '\n');
    if (nl) *nl = 0;
    if (r == FPV_OK) logf_("betaflight cli \"%s...\": ok", first);
    else logf_("betaflight cli \"%s...\" failed: %s (is Configurator connected in CLI mode?)", first, fpv_last_error());
    if (out) fpv_free(out);
}

static void war_apply(void);
static void apply_option(int i, int changed);
static int current_preset(char *out, size_t n);
static void seed_new_quads(void);

static int ascii_tolower(int c) {
    return (c >= 'A' && c <= 'Z') ? c + ('a' - 'A') : c;
}

static int ascii_strncasecmp(const char *a, const char *b, size_t n) {
    for (size_t i = 0; i < n; i++) {
        int ca = ascii_tolower((unsigned char)a[i]);
        int cb = ascii_tolower((unsigned char)b[i]);
        if (ca != cb || ca == 0) return ca - cb;
    }
    return 0;
}

static int ascii_strcasecmp(const char *a, const char *b) {
    while (*a && *b) {
        int ca = ascii_tolower((unsigned char)*a++);
        int cb = ascii_tolower((unsigned char)*b++);
        if (ca != cb) return ca - cb;
    }
    return ascii_tolower((unsigned char)*a) - ascii_tolower((unsigned char)*b);
}

/* Parses and sanitizes Betaflight CLI rate/expo lines from `in` into `out` (newline-separated,
 * NUL-terminated, without a trailing `save`). Returns the count of valid rate lines, or 0 if
 * empty or invalid. */
HOST_API int fpvhost_sanitize_rates(const char *in, char *out, size_t out_size) {
    /* Limits from the bundled Betaflight build. */
    static const struct { const char *name; int min_value, max_value; } keys[] = {
        {"rates_type", 0, 0},
        {"roll_rc_rate", 1, 255}, {"pitch_rc_rate", 1, 255}, {"yaw_rc_rate", 1, 255},
        {"roll_srate", 0, 255}, {"pitch_srate", 0, 255}, {"yaw_srate", 0, 255},
        {"roll_expo", 0, 100}, {"pitch_expo", 0, 100}, {"yaw_expo", 0, 100},
        {"roll_rate_limit", 200, 1998}, {"pitch_rate_limit", 200, 1998}, {"yaw_rate_limit", 200, 1998},
        {"thr_mid", 0, 100}, {"thr_expo", 0, 100}
    };
    static const char *const rate_types[] = {"ACTUAL", "BETAFLIGHT", "RACEFLIGHT", "KISS", "QUICK"};
    if (out && out_size > 0) out[0] = 0;
    if (!in || !out || out_size < 2) return 0;
    if ((unsigned char)in[0] == 0xEF && (unsigned char)in[1] == 0xBB && (unsigned char)in[2] == 0xBF) in += 3;

    size_t used = 0;
    int count = 0;
    const char *p = in;
    while (*p) {
        const char *ls = p;
        while (*p && *p != '\r' && *p != '\n') p++;
        const char *le = p;
        while (*p == '\r' || *p == '\n') p++;

        const char *ce = le;
        for (const char *c = ls; c < le; c++) {
            if (*c == '#') {
                ce = c;
                break;
            }
        }
        while (ls < ce && (*ls == ' ' || *ls == '\t')) ls++;
        while (ce > ls && (ce[-1] == ' ' || ce[-1] == '\t')) ce--;
        if (ls == ce) continue;

        int clean_ascii = 1;
        for (const char *c = ls; c < ce; c++) {
            unsigned char u = (unsigned char)*c;
            if (u != '\t' && (u < 0x20 || u > 0x7E)) {
                clean_ascii = 0;
                break;
            }
        }

        char canon[96];
        canon[0] = 0;
        size_t len = (size_t)(ce - ls);
        if (len >= 11 && ascii_strncasecmp(ls, "rateprofile", 11) == 0 &&
            (len == 11 || ls[11] == ' ' || ls[11] == '\t')) {
            if (!clean_ascii || len == 11) { out[0] = 0; return 0; }
            const char *v = ls + 11;
            while (v < ce && (*v == ' ' || *v == '\t')) v++;
            if (v == ce || ce - v > 2) { out[0] = 0; return 0; }
            int idx = 0;
            for (const char *d = v; d < ce; d++) {
                if (*d < '0' || *d > '9') { out[0] = 0; return 0; }
                idx = idx * 10 + (*d - '0');
            }
            if (idx > 3) { out[0] = 0; return 0; }
            snprintf(canon, sizeof canon, "rateprofile %d", idx);
        } else if (len > 3 && ascii_strncasecmp(ls, "set", 3) == 0 && (ls[3] == ' ' || ls[3] == '\t')) {
            const char *ks = ls + 3;
            while (ks < ce && (*ks == ' ' || *ks == '\t')) ks++;
            const char *ke = ks;
            while (ke < ce && ((*ke >= 'a' && *ke <= 'z') || (*ke >= 'A' && *ke <= 'Z') ||
                               (*ke >= '0' && *ke <= '9') || *ke == '_')) {
                ke++;
            }
            size_t klen = (size_t)(ke - ks);
            int matched = -1;
            for (size_t k = 0; k < sizeof keys / sizeof keys[0]; k++) {
                if (strlen(keys[k].name) == klen && ascii_strncasecmp(ks, keys[k].name, klen) == 0) {
                    matched = (int)k;
                    break;
                }
            }
            if (matched < 0) continue;
            if (!clean_ascii) { out[0] = 0; return 0; }
            const char *eq = ke;
            while (eq < ce && (*eq == ' ' || *eq == '\t')) eq++;
            if (eq == ce || *eq != '=') { out[0] = 0; return 0; }
            const char *vs = eq + 1;
            while (vs < ce && (*vs == ' ' || *vs == '\t')) vs++;
            if (vs == ce) { out[0] = 0; return 0; }
            size_t vlen = (size_t)(ce - vs);
            if (matched == 0) {
                const char *rt = NULL;
                for (size_t t = 0; t < sizeof rate_types / sizeof rate_types[0]; t++) {
                    if (strlen(rate_types[t]) == vlen && ascii_strncasecmp(vs, rate_types[t], vlen) == 0) {
                        rt = rate_types[t];
                        break;
                    }
                }
                if (!rt) { out[0] = 0; return 0; }
                snprintf(canon, sizeof canon, "set rates_type = %s", rt);
            } else {
                if (vlen > 4) { out[0] = 0; return 0; }
                int val = 0;
                for (const char *d = vs; d < ce; d++) {
                    if (*d < '0' || *d > '9') { out[0] = 0; return 0; }
                    val = val * 10 + (*d - '0');
                }
                if (val < keys[matched].min_value || val > keys[matched].max_value) { out[0] = 0; return 0; }
                snprintf(canon, sizeof canon, "set %s = %d", keys[matched].name, val);
            }
        } else {
            continue;
        }

        size_t clen = strlen(canon);
        size_t need = (used ? 1 : 0) + clen + 1;
        if (used + need > out_size) { out[0] = 0; return 0; }
        if (used) out[used++] = '\n';
        memcpy(out + used, canon, clen + 1);
        used += clen;
        count++;
    }
    if (!count) out[0] = 0;
    return count;
}

/* The transport can return FPV_OK with an error in Betaflight's reply.
 * Check the whole import before saving anything to the quad's EEPROM. */
static const char *rate_command(const char *script, int saving) {
    char *out = NULL;
    fpv_result r = fpv_cli_exec(script, &out);
    const char *error = NULL;
    if (r == FPV_ERROR_BUSY) error = "close Configurator CLI and retry";
    else if (r != FPV_OK || !out || !*out || strstr(out, "###ERROR") || strstr(out, "# refused:") ||
             strstr(out, "Unknown command") || (saving && !strstr(out, "# saving")))
        error = saving ? "Betaflight save failed" : "Betaflight rejected rates";
    if (out) fpv_free(out);
    return error;
}

static const char *write_rates(const char *commands) {
    const char *error = rate_command(commands, 0);
    return error ? error : rate_command("save", 1);
}

static const char *apply_custom_rates_file(void) {
#ifdef _WIN32
    FILE *f = _wfopen(g_custom_rates, L"rb");
#else
    FILE *f = fopen(g_custom_rates, "rb");
#endif
    if (!f) return "custom_rates.txt unavailable";
    char raw[16384], clean[4096];
    size_t n = fread(raw, 1, sizeof raw, f);
    int bad = ferror(f) || n == sizeof raw || memchr(raw, 0, n);
    fclose(f);
    if (bad) return "invalid custom_rates.txt";
    raw[n] = 0;
    int lines = fpvhost_sanitize_rates(raw, clean, sizeof clean);
    if (!lines) return "no valid saved rates";
    const char *error = write_rates(clean);
    if (!error) logf_("custom rates: applied %d line(s) from custom_rates.txt", lines);
    return error;
}

static const char *apply_rates(int choice) {
    if (!choice) return NULL; /* Keep current */
    if (choice == RATES_CUSTOM) return apply_custom_rates_file();
    const int *s = RATE_SET[choice];
    char cmd[512];
    snprintf(cmd, sizeof cmd,
             "set rates_type = ACTUAL\nset roll_rc_rate = %d\nset pitch_rc_rate = %d\nset yaw_rc_rate = %d\n"
             "set roll_srate = %d\nset pitch_srate = %d\nset yaw_srate = %d\n"
             "set roll_expo = %d\nset pitch_expo = %d\nset yaw_expo = %d",
             s[0], s[0], s[0], s[1], s[1], s[1], s[2], s[2], s[2]);
    return write_rates(cmd);
}

/* Keep the previous selection on disk until the debounced click succeeds. */
static int g_saved_rates;
static char g_rate_target[128];
static int g_rate_target_known;
static char g_paste_rates_status[48];
static void ui_publish_actions(void);
static void save_settings(void);

static void rates_status(const char *error) {
    snprintf(g_paste_rates_status, sizeof g_paste_rates_status, "%s", error ? error : "");
    if (error) logf_("rates: %s", error);
    publish_menu();
    if (LIBFPV_MENU) ui_publish_actions();
}

static void keep_quad_rates(void) {
    g_pending &= ~(1u << O_RATES);
    g_opt[O_RATES] = g_saved_rates = 0;
    save_settings();
    rates_status(NULL);
}

static void rates_on_switch(void) {
    if (on_wing()) {
        g_pending &= ~(1u << O_RATES);
        return;
    }
    /* Don't write a delayed selection to the wrong quad. A click made on
     * the new preset before the poll caught up still belongs to it. */
    if (g_pending & (1u << O_RATES)) {
        if (g_rate_target_known && g_active_preset_known && !strcmp(g_rate_target, g_active_preset)) return;
        keep_quad_rates();
        return;
    }
    /* Only an explicit Custom choice follows the pilot. Built-ins are
     * one-shot writes to the selected quad, so show Keep current again. */
    if (g_opt[O_RATES] == RATES_CUSTOM) {
        rates_status(apply_custom_rates_file());
    } else if (g_opt[O_RATES]) {
        keep_quad_rates();
    }
}

static void note_preset_switched(const char *preset_file) {
    if (preset_file && preset_file[0]) {
        snprintf(g_active_preset, sizeof g_active_preset, "%s", preset_file);
        g_active_preset_known = 1;
    } else {
        g_active_preset_known = current_preset(g_active_preset, sizeof g_active_preset);
    }
    if (LIBFPV_MENU) seed_new_quads();
    rates_on_switch();
    if (!LIBFPV_MENU && g_opt[O_THR_EXPO]) apply_option(O_THR_EXPO, 1);
}

/* Applies option i to libfpv. `changed`: the player just changed it (rates and expo are written
 * into Betaflight only then; Betaflight keeps them itself). */
static void apply_option(int i, int changed) {
    int v = g_opt[i];
    char cmd[512];
    switch (i) {
    case O_PRESET:
        if (changed && g_drone && preset_name(v)) {
            fpv_result r = fpv_drone_set_preset(g_drone, preset_name(v));
            logf_("preset \"%s\": %s", preset_name(v), r == FPV_OK ? "ok" : fpv_last_error());
            if (r == FPV_OK) note_preset_switched(NULL);
        }
        break;
    case O_FOV: fpv_camera_set_fov(v ? 60.0f + 10.0f * v : 0.0f); break;
    case O_PHYSICS: {
        uint32_t o = fpv_sim_get_options() &
                     ~(uint32_t)(FPV_SIM_NO_BATTERY_DRAIN | FPV_SIM_PHYSICS_V3 | FPV_SIM_GRAVITY_BOOST_MASK);
        if (!g_battery_drain) o |= FPV_SIM_NO_BATTERY_DRAIN;
        if (v) o |= FPV_SIM_PHYSICS_V3 | ((uint32_t)(v - 1) << 3); /* FPV_SIM_GRAVITY_BOOST_* */
        fpv_sim_set_options(o);
        /* libfpv takes it when it next loads the quad: load it again. With libfpv's own window the
         * quad is libfpv's choice, which it does not tell: then from the next take-off. */
        if (changed && g_drone && LIBFPV_MENU) logf_("physics %s: from the next take-off", PHYSICS_NAMES[v]);
        if (changed && g_drone && !LIBFPV_MENU && preset_name(g_opt[O_PRESET])) {
            fpv_result r = fpv_drone_set_preset(g_drone, preset_name(g_opt[O_PRESET]));
            logf_("physics %s: %s", PHYSICS_NAMES[v], r == FPV_OK ? "ok" : fpv_last_error());
        }
        break;
    }
    case O_THR_EXPO:
        if (changed && v) {
            snprintf(cmd, sizeof cmd, "set thr_expo = %d\nsave", EXPO_SET[v]);
            cli(cmd);
        }
        break;
    case O_WAR_MODE:
        if (changed) war_apply();
        break;
    case O_HEAR:
        if (g_drone) fpv_set_view(v ? FPV_VIEW_PILOT : FPV_VIEW_FPV);
        break;
    /* libfpv ends its mix with tanh(): at full volume full throttle drives it hard into
     * saturation (loud, gritty, clipped). MOTOR_HEADROOM keeps 100% well below that. */
    case O_MOTOR_VOL: fpv_audio_set_volume(MOTOR_HEADROOM * 0.1f * v); break;
    case O_TONE: InterlockedExchange(&g_soft_tone, !v); break;
    case O_BEEP_VOL: fpv_audio_set_beep_volume(0.1f * v); break;
    case O_WIND_VOL: fpv_audio_set_wind_noise_volume(0.1f * v); break;
    case O_SIGNAL_LOSS: {
        /* Drawn by the receiver or fallback overlay from libfpv's analog signal (publish_signal); nothing to tell
         * libfpv. Its radio link simulation (the drone losing control far away) is not offered,
         * so keep it off, also for players whose libfpv settings had it on. */
        fpv_rc_link_config c;
        fpv_rc_link_config_defaults(&c);
        c.struct_size = sizeof c;
        fpv_rc_link_get_config(&c);
        if (c.enabled) {
            c.enabled = 0;
            fpv_rc_link_set_config(&c);
        }
        break;
    }
    default: break;
    }
}

static void save_settings(void) {
    Setting set[O_COUNT + 4];
    size_t n = 0;
    for (int i = 0; i < O_COUNT; i++) {
        if (i == O_NPC_REACTIONS && !g_reactions_changed) continue;
        if (i == O_CONFIGURATOR || (i == O_RATES && (g_pending & (1u << O_RATES)))) continue;
        Setting *entry = &set[n++];
        entry->key = OPTS[i].key;
        if (i == O_PRESET) {
            const char *name = preset_name(g_opt[i]);
            snprintf(entry->value, sizeof entry->value, "%s", name ? name : "");
        } else {
            snprintf(entry->value, sizeof entry->value, "%d", g_opt[i]);
        }
    }
    set[n++] = (Setting){"battery_drain", {(char)('0' + !!g_battery_drain)}};
    set[n++] = (Setting){"radio_only_flying", {(char)('0' + !!g_radio_only)}};
    set[n++] = (Setting){"moving_surfaces", {(char)('0' + !!g_moving_surfaces)}};
    set[n++] = (Setting){"drone_model", {(char)('0' + !!g_bridge.drone_model)}};
    settings_write(set, n);
}

/* Existing installations can have [mod] peds = false. Read this one simple
 * key beside the mod as the initial Fly value. A saved choice wins. */
static int reactions_default(void) {
#ifdef _WIN32
    wchar_t path[MAX_PATH * 2 + 32], value[32];
    wcscpy(path, g_ini);
    wchar_t *slash = wcsrchr(path, L'\\');
    if (!slash) return OPTS[O_NPC_REACTIONS].def;
    wcscpy(slash + 1, L"mods\\larp_fpv.toml");
    GetPrivateProfileStringW(L"mod", L"peds", L"", value, 32, path);
    value[wcscspn(value, L" \t#;")] = 0;
    return _wcsicmp(value, L"false") && _wcsicmp(value, L"off") &&
           _wcsicmp(value, L"no") && wcscmp(value, L"0");
#else
    char value[32];
    ini_read(g_toml, "mod", "peds", value, sizeof value);
    return strcasecmp(value, "false") && strcasecmp(value, "off") && strcasecmp(value, "no") && strcmp(value, "0");
#endif
}

static void load_settings(void) {
    g_reactions_changed = 0;
    for (int i = 0; i < O_COUNT; i++) {
        int def = i == O_NPC_REACTIONS ? reactions_default() : OPTS[i].def;
        int v = setting_int(OPTS[i].key, def);
        if (v < 0 || v >= opt_count(i)) v = def;
        g_opt[i] = v;
    }
    g_saved_rates = g_opt[O_RATES];
    g_battery_drain = setting_int("battery_drain", 0) != 0;
    g_radio_only = setting_int("radio_only_flying", 1) != 0;
    g_moving_surfaces = setting_int("moving_surfaces", 1) != 0;
    int margin = setting_int("surface_margin_mm", 20);
    g_surface_margin = (margin < 0 ? 0 : margin > 100 ? 100 : margin) * 0.001f;
    g_riding_grip = setting_int("riding_grip", 100);
    if (g_riding_grip < 0) g_riding_grip = 0;
    if (g_riding_grip > 300) g_riding_grip = 300;
    g_camera_hz = setting_int("camera_hz", 1000);
    if (g_camera_hz < 100) g_camera_hz = 100;
    if (g_camera_hz > 2000) g_camera_hz = 2000;
    logf_("camera writes: %d a second while flying", g_camera_hz);
    logf_("surface margin %.0f mm, riding grip %d%%", g_surface_margin * 1000.0f, g_riding_grip);
    /* drone_model = 0: no drone drawn where it flies; 1: the game's prop */
    g_bridge.drone_model = setting_int("drone_model", 1);
    if (g_bridge.drone_model > 1) g_bridge.drone_model = 1;
    char name[256];
    setting_text("preset", name, sizeof name);
    int found = -1, fallback = 0;
    for (int i = 0; i < opt_count(O_PRESET); i++) {
        const char *p = preset_name(i);
        if (!p) break;
        if (name[0] && strcmp(p, name) == 0) found = i;
        if (strcmp(p, DEFAULT_PRESET) == 0) fallback = i;
    }
    g_opt[O_PRESET] = found >= 0 ? found : fallback;
}

/* Diagnostics: the menu opens the Betaflight app on RELAY_PORT, and this passes every byte on to
 * libfpv's Configurator port unchanged, recording both directions in configurator.trace next to
 * larpfpv.ini (records: 'C' app->drone or 'D' drone->app, uint32 ms, uint32 length, bytes). */
#ifdef _WIN32
#define RELAY_PORT 5770
static int g_relay_port = RELAY_PORT;
static int g_cfg_port = 5761;
static CRITICAL_SECTION g_trace_lock;
static FILE *g_trace;

typedef struct RelayPipe {
    SOCKET from, to;
    char dir;
} RelayPipe;

/* The Betaflight app turns arming off when it connects (MSP_SET_ARMING_DISABLED), like on a real
 * quad, but a closed tab never turns it back on. So once the app has gone, this opens a short
 * connection of its own and sends "arming allowed" (MSP 99, 0, 0). */
static int send_all(SOCKET s, const uint8_t *p, int n);

static void send_arming_enable(void) {
    Sleep(300); /* let libfpv see the app's connection close first */
    SOCKET s = socket(AF_INET, SOCK_STREAM, IPPROTO_TCP);
    if (s == INVALID_SOCKET) return;
    struct sockaddr_in a;
    memset(&a, 0, sizeof a);
    a.sin_family = AF_INET;
    a.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    a.sin_port = htons((u_short)g_cfg_port);
    DWORD tmo = 1000;
    setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, (const char *)&tmo, sizeof tmo);
    int ok = 0;
    if (connect(s, (struct sockaddr *)&a, sizeof a) == 0) {
        static const char req[] =
            "GET / HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
            "Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n"
            "Sec-WebSocket-Protocol: binary\r\n\r\n";
        char buf[1024];
        int got = 0;
        if (send_all(s, (const uint8_t *)req, (int)sizeof req - 1)) {
            while (got < (int)sizeof buf - 1) {
                int n = recv(s, buf + got, (int)sizeof buf - 1 - got, 0);
                if (n <= 0) break;
                got += n;
                buf[got] = 0;
                if (strstr(buf, "\r\n\r\n")) break;
            }
        }
        if (strstr(buf, " 101 ")) {
            /* masked client frame (mask 0), payload $M< len 2 cmd 99 [0 0] checksum */
            static const uint8_t frame[] = {0x82, 0x88, 0, 0, 0, 0, '$', 'M', '<', 2, 99, 0, 0, 2 ^ 99};
            if (send_all(s, frame, sizeof frame)) {
                int n = recv(s, buf, sizeof buf, 0);
                ok = n > 0;
            }
        }
    }
    closesocket(s);
    logf_("Betaflight app gone: arming allowed again%s", ok ? "" : " (no answer)");
}

static DWORD WINAPI relay_pump(void *arg) {
    RelayPipe *p = (RelayPipe *)arg;
    char buf[8192];
    for (;;) {
        int n = recv(p->from, buf, sizeof buf, 0);
        if (n <= 0) break;
        EnterCriticalSection(&g_trace_lock);
        if (g_trace) {
            uint32_t ms = (uint32_t)GetTickCount64(), len = (uint32_t)n;
            fputc(p->dir, g_trace);
            fwrite(&ms, 4, 1, g_trace);
            fwrite(&len, 4, 1, g_trace);
            fwrite(buf, 1, (size_t)n, g_trace);
            fflush(g_trace);
        }
        LeaveCriticalSection(&g_trace_lock);
        int off = 0;
        while (off < n) {
            int w = send(p->to, buf + off, n - off, 0);
            if (w <= 0) goto done;
            off += w;
        }
    }
done:
    shutdown(p->to, SD_SEND);
    shutdown(p->from, SD_RECEIVE);
    if (p->dir == 'C') send_arming_enable(); /* the app side ended */
    return 0;
}

static void trace_record(char dir, const uint8_t *data, uint32_t len) {
    EnterCriticalSection(&g_trace_lock);
    if (g_trace) {
        uint32_t ms = (uint32_t)GetTickCount64();
        fputc(dir, g_trace);
        fwrite(&ms, 4, 1, g_trace);
        fwrite(&len, 4, 1, g_trace);
        if (len) fwrite(data, 1, len, g_trace);
        fflush(g_trace);
    }
    LeaveCriticalSection(&g_trace_lock);
}

static int send_all(SOCKET s, const uint8_t *p, int n) {
    while (n > 0) {
        int w = send(s, (const char *)p, n, 0);
        if (w <= 0) return 0;
        p += w;
        n -= w;
    }
    return 1;
}

/* Sends `n` bytes to the app as one binary websocket message (server frames are not masked). */
static int ws_send_binary(SOCKET s, const uint8_t *p, int n) {
    uint8_t h[4];
    int hl;
    h[0] = 0x82;
    if (n < 126) { h[1] = (uint8_t)n; hl = 2; }
    else { h[1] = 126; h[2] = (uint8_t)(n >> 8); h[3] = (uint8_t)n; hl = 4; }
    trace_record('A', p, (uint32_t)n); /* what the app gets */
    return send_all(s, h, hl) && send_all(s, p, n);
}

/* Length of the MSP message at the start of b (0: not complete yet, -1: not an MSP message). */
static int msp_frame_len(const uint8_t *b, int n) {
    if (n < 1 || b[0] != '$') return -1;
    if (n < 2) return 0;
    if (b[1] == 'M') {
        if (n < 4) return 0;
        if (b[3] == 255) {
            if (n < 7) return 0;
            return 8 + (b[5] | (b[6] << 8));
        }
        return 6 + b[3];
    }
    if (b[1] == 'X') {
        if (n < 8) return 0;
        return 9 + (b[6] | (b[7] << 8));
    }
    return -1;
}

/* Drone -> app. libfpv's websocket server sends each reply in pieces (often "$", "M", ">" and
 * the rest as separate messages), and the Betaflight app drops replies that arrive in more than
 * two pieces, retries, and gives up on the connection. So this takes the drone's frames apart and
 * passes each MSP reply on as one message. Anything else (CLI text, control frames) goes on as
 * it comes. */
static DWORD WINAPI relay_down(void *arg) {
    RelayPipe *p = (RelayPipe *)arg;
    static const int CAP = 1 << 17;
    uint8_t *in = (uint8_t *)malloc(CAP), *data = (uint8_t *)malloc(CAP);
    int inlen = 0, datalen = 0, http = 1;
    ULONGLONG data_at = 0;
    for (;;) {
        fd_set rd;
        FD_ZERO(&rd);
        FD_SET(p->from, &rd);
        struct timeval tv = {0, 30000};
        int r = select(0, &rd, NULL, NULL, &tv);
        if (r < 0) break;
        if (r > 0) {
            int n = recv(p->from, (char *)in + inlen, CAP - inlen, 0);
            if (n <= 0) break;
            trace_record(p->dir, in + inlen, (uint32_t)n);
            inlen += n;
        }
        if (http) {
            /* the upgrade answer goes on untouched */
            for (int i = 3; i < inlen; i++) {
                if (in[i - 3] == '\r' && in[i - 2] == '\n' && in[i - 1] == '\r' && in[i] == '\n') {
                    if (!send_all(p->to, in, i + 1)) goto done;
                    memmove(in, in + i + 1, (size_t)(inlen - i - 1));
                    inlen -= i + 1;
                    http = 0;
                    break;
                }
            }
            if (http) {
                if (inlen == CAP) goto done;
                continue;
            }
        }
        /* whole websocket frames out of `in` */
        for (;;) {
            if (inlen < 2) break;
            int op = in[0] & 0x0F, hl = 2;
            uint64_t len = in[1] & 0x7F;
            int masked = (in[1] & 0x80) != 0;
            if (len == 126) { if (inlen < 4) break; len = ((uint64_t)in[2] << 8) | in[3]; hl = 4; }
            else if (len == 127) { if (inlen < 10) break; len = 0; for (int k = 2; k < 10; k++) len = (len << 8) | in[k]; hl = 10; }
            if (masked) hl += 4;
            if (len > (uint64_t)(CAP / 2) || (uint64_t)inlen < hl + len) {
                if (len > (uint64_t)(CAP / 2)) goto done;
                break;
            }
            int total = hl + (int)len;
            if (op == 0 || op == 1 || op == 2) {
                uint8_t *pl = in + hl;
                if (masked) for (int k = 0; k < (int)len; k++) pl[k] ^= in[hl - 4 + (k & 3)];
                if (datalen + (int)len > CAP) goto done;
                memcpy(data + datalen, pl, len);
                datalen += (int)len;
                data_at = GetTickCount64();
            } else {
                if (!send_all(p->to, in, total)) goto done; /* close, ping, pong */
            }
            memmove(in, in + total, (size_t)(inlen - total));
            inlen -= total;
        }
        /* complete MSP replies out of `data`, each as one message */
        while (datalen > 0) {
            int f = msp_frame_len(data, datalen);
            int send_n;
            if (f > 0 && f <= datalen) send_n = f;
            else if (f < 0) {
                /* not MSP (CLI text): up to the next '$' */
                send_n = 1;
                while (send_n < datalen && data[send_n] != '$') send_n++;
            } else if (GetTickCount64() - data_at > 200) send_n = datalen; /* a stalled piece */
            else break;
            if (!ws_send_binary(p->to, data, send_n)) goto done;
            memmove(data, data + send_n, (size_t)(datalen - send_n));
            datalen -= send_n;
        }
    }
done:
    shutdown(p->to, SD_SEND);
    shutdown(p->from, SD_RECEIVE);
    free(in);
    free(data);
    return 0;
}

static DWORD WINAPI relay_thread(void *arg) {
    (void)arg;
    WSADATA wsa;
    if (WSAStartup(MAKEWORD(2, 2), &wsa) != 0) return 0;
    SOCKET ls = socket(AF_INET, SOCK_STREAM, IPPROTO_TCP);
    struct sockaddr_in a;
    memset(&a, 0, sizeof a);
    a.sin_family = AF_INET;
    a.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    a.sin_port = htons((u_short)g_relay_port);
    if (ls == INVALID_SOCKET || bind(ls, (struct sockaddr *)&a, sizeof a) != 0 || listen(ls, 4) != 0) {
        logf_("configurator relay: cannot listen on %d (%d)", g_relay_port, WSAGetLastError());
        return 0;
    }
    logf_("configurator relay on %d, recording to configurator.trace", g_relay_port);
    for (;;) {
        SOCKET c = accept(ls, NULL, NULL);
        if (c == INVALID_SOCKET) break;
        SOCKET s = socket(AF_INET, SOCK_STREAM, IPPROTO_TCP);
        struct sockaddr_in b = a;
        b.sin_port = htons((u_short)g_cfg_port);
        if (s == INVALID_SOCKET || connect(s, (struct sockaddr *)&b, sizeof b) != 0) {
            logf_("configurator relay: cannot reach libfpv on %d (%d)", g_cfg_port, WSAGetLastError());
            closesocket(c);
            if (s != INVALID_SOCKET) closesocket(s);
            continue;
        }
        int one = 1;
        setsockopt(c, IPPROTO_TCP, TCP_NODELAY, (const char *)&one, sizeof one);
        setsockopt(s, IPPROTO_TCP, TCP_NODELAY, (const char *)&one, sizeof one);
        EnterCriticalSection(&g_trace_lock);
        if (g_trace) {
            uint32_t ms = (uint32_t)GetTickCount64(), len = 0;
            fputc('N', g_trace); /* a new connection */
            fwrite(&ms, 4, 1, g_trace);
            fwrite(&len, 4, 1, g_trace);
            fflush(g_trace);
        }
        LeaveCriticalSection(&g_trace_lock);
        RelayPipe *up = (RelayPipe *)malloc(sizeof *up), *down = (RelayPipe *)malloc(sizeof *down);
        up->from = c; up->to = s; up->dir = 'C';
        down->from = s; down->to = c; down->dir = 'D';
        HANDLE t1 = CreateThread(NULL, 0, relay_pump, up, 0, NULL);
        HANDLE t2 = CreateThread(NULL, 0, relay_down, down, 0, NULL);
        /* sockets and pipes are left to the process: a handful per session, for diagnostics */
        if (t1) CloseHandle(t1);
        if (t2) CloseHandle(t2);
    }
    return 0;
}

static void start_relay(void) {
    InitializeCriticalSection(&g_trace_lock);
    wchar_t path[MAX_PATH * 2];
    wcscpy(path, g_ini);
    wchar_t *slash = wcsrchr(path, L'\\');
    if (slash) wcscpy(slash + 1, L"configurator.trace");
    g_trace = _wfopen(path, L"wb");
    HANDLE t = CreateThread(NULL, 0, relay_thread, NULL, 0, NULL);
    if (t) CloseHandle(t);
}

#endif

/* Changes option i by one step (delta 0: the row's action). */
static void change_option(int i, int delta) {
    if (i < 0 || i >= O_COUNT) return;
    if (i == O_CONFIGURATOR) {
        if (delta == 0) {
            /* The Betaflight app connects by itself when the page is opened with ?connect=. */
            fpv_configurator_info info;
            memset(&info, 0, sizeof info);
            info.struct_size = sizeof info;
            int ok = fpv_configurator_get_info(&info) == FPV_OK;
            if (ok && info.client_count > 0) {
                /* A second app tab on the same drone fights the first one over every save. */
                logf_("Betaflight app already connected (%d); not opening another", info.client_count);
                return;
            }
#ifdef _WIN32
            g_cfg_port = ok && info.port ? info.port : 5761;
            int port = g_relay_port; /* through the recording relay, for now */
            wchar_t url[128];
            _snwprintf(url, 128, L"https://app.betaflight.com/?connect=ws%%3A%%2F%%2Flocalhost%%3A%d", port);
            HINSTANCE r = ShellExecuteW(NULL, L"open", url, NULL, NULL, SW_SHOWNORMAL);
            logf_("opened Betaflight Configurator in the browser (%lld)", (long long)(intptr_t)r);
#else
            /* The active Fly tab connects directly to libfpv. No trace relay. */
            if (ok && info.enabled) logf_("Configurator available at %s", info.url);
#endif
        }
        return;
    }
    if (delta == 0) delta = 1;
    int n = opt_count(i);
    g_opt[i] = ((g_opt[i] + delta) % n + n) % n;
    if (i == O_NPC_REACTIONS) g_reactions_changed = 1;
    char text[64];
    opt_text(i, text, sizeof text);
    logf_("option %s: %s", OPTS[i].label, text);
    if (i == O_RATES && !g_opt[i]) {
        /* Stop following Custom immediately, even during a rapid switch. */
        keep_quad_rates();
        return;
    }
    if (i == O_PRESET || i == O_RATES || i == O_THR_EXPO || i == O_PHYSICS || i == O_WAR_MODE) {
        /* Switching quads reboots Betaflight and rates are written into it: wait until the
         * player stops on a value, so stepping through the list writes nothing on the way. */
        if (i == O_RATES) g_rate_target_known = current_preset(g_rate_target, sizeof g_rate_target);
        g_pending |= 1u << i;
        g_pending_at = GetTickCount64() + 1200;
    } else {
        apply_option(i, 1);
    }
    save_settings();
    publish_menu();
}

static void apply_pending(void) {
    if (!g_pending || GetTickCount64() < g_pending_at) return;
    for (int i = 0; i < O_COUNT; i++) {
        if (!(g_pending & (1u << i))) continue;
        if (i != O_RATES) {
            apply_option(i, 1);
            continue;
        }
        char now[128];
        int same = g_rate_target_known && current_preset(now, sizeof now) && !strcmp(now, g_rate_target);
        if (!same) {
            keep_quad_rates();
            rates_status("check quad and retry");
            continue;
        }
        const char *error = apply_rates(g_opt[i]);
        g_pending &= ~(1u << O_RATES);
        if (error) g_opt[i] = g_saved_rates;
        else {
            g_saved_rates = g_opt[i];
            save_settings();
        }
        rates_status(error);
    }
    g_pending = 0;
}

/* Shows the elements the player asked for (average cell voltage, speed, altitude) along the
 * bottom of Betaflight's OSD once, if none of them is on yet. After that the OSD is the
 * player's, in Betaflight Configurator's OSD tab. */
static void seed_osd(void) {
    if (setting_int("osd_seeded", 0)) return;
    static const char *const names[3] = {"osd_avg_cell_voltage_pos", "osd_gps_speed_pos", "osd_altitude_pos"};
    char *out = NULL;
    if (fpv_cli_exec("get osd_avg_cell_voltage_pos\nget osd_gps_speed_pos\nget osd_altitude_pos", &out) != FPV_OK) {
        logf_("osd: could not read Betaflight's OSD layout: %s", fpv_last_error());
        return;
    }
    int visible = 0;
    for (int i = 0; i < 3 && out; i++) {
        const char *at = strstr(out, names[i]);
        const char *eq = at ? strchr(at, '=') : NULL;
        if (eq && (atoi(eq + 1) & 0x800)) visible = 1;
    }
    if (out) fpv_free(out);
    if (!visible) {
        /* Row 12 (the last row an NTSC OSD shows), columns 1, 12 and 23; 0x800 = shown. */
        cli("set osd_avg_cell_voltage_pos = 2433\nset osd_gps_speed_pos = 2444\nset osd_altitude_pos = 2455\nsave");
        logf_("osd: turned on average cell voltage, speed and altitude");
    }
    setting_save("osd_seeded", "1");
}

#include "osd_layouts.h"

enum { OSD_LAYOUT_COUNT = sizeof OSD_LAYOUTS / sizeof OSD_LAYOUTS[0] };
static unsigned char g_layout_pending[OSD_LAYOUT_COUNT]; /* the quad has no configuration yet */

static int eeprom_exists(const char *stem) {
#ifdef _WIN32
    wchar_t out[MAX_PATH * 2];
    wchar_t dir[MAX_PATH * 2], w[64];
    MultiByteToWideChar(CP_UTF8, 0, g_bridge.data_dir, -1, dir, MAX_PATH * 2);
    MultiByteToWideChar(CP_UTF8, 0, stem, -1, w, 64);
    _snwprintf(out, MAX_PATH * 2, L"%ls\\eeprom\\%ls.eeprom", dir, w);
    return GetFileAttributesW(out) != INVALID_FILE_ATTRIBUTES;
#else
    char out[PATH_MAX];
    int n = snprintf(out, sizeof out, "%s/eeprom/%s.eeprom", g_bridge.data_dir, stem);
    return n > 0 && (size_t)n < sizeof out && access(out, F_OK) == 0;
#endif
}

/* Before libfpv starts: which quads have never flown on this PC (no Betaflight configuration). */
static void note_new_quads(void) {
    for (int i = 0; i < OSD_LAYOUT_COUNT; i++) {
        g_layout_pending[i] = !eeprom_exists(OSD_LAYOUTS[i].eeprom);
    }
}

/* A quad's configuration was just created (its first flight): it is the one Betaflight runs now,
 * so give it its starting OSD. */
static void seed_new_quads(void) {
    for (int i = 0; i < OSD_LAYOUT_COUNT; i++) {
        if (!g_layout_pending[i]) continue;
        if (!eeprom_exists(OSD_LAYOUTS[i].eeprom)) continue;
        char *out = NULL;
        fpv_result r = fpv_cli_exec(OSD_LAYOUTS[i].cli, &out);
        if (out) fpv_free(out);
        if (r == FPV_ERROR_BUSY) continue; /* the Configurator's CLI tab is open: later */
        g_layout_pending[i] = 0;
        logf_("osd: %s's starting layout: %s", OSD_LAYOUTS[i].eeprom, r == FPV_OK ? "ok" : fpv_last_error());
    }
}

/* Betaflight refuses to save (MSP_EEPROM_WRITE) while the drone is armed, and the app shows no
 * error for it: a radio with its arm switch on made every Configurator save vanish. So while the
 * app is connected the drone is held disarmed, like a real quad on the Configurator's USB: libfpv
 * gets idle channels (throttle low, every switch off) in place of the radio. */
static int g_cfg_clients;

static void hold_disarmed(void) {
    /* Arming itself is blocked by Betaflight while the app is connected (the app sends
     * MSP_SET_ARMING_DISABLED; libfpv is patched to honour it, see send_arming_enable), so the
     * radio stays live: sticks and switches show in the app, only arming is refused. */
    static int connected;
    if ((g_cfg_clients > 0) != connected) {
        connected = g_cfg_clients > 0;
        logf_(connected ? "Betaflight app connected: arming blocked until it closes" : "Betaflight app closed");
    }
}

/* Tells libfpv whether the gamepad may fly (g_radio_only). */
static void apply_radio_only(void) {
    fpv_input_set_radio_only(g_radio_only);
    logf_("gamepad while flying: %s", g_radio_only ? "ignored while a radio is connected" : "flies when no radio is set up");
}

/* Logs which device flies whenever it changes (libfpv logs each device it finds, with its guid). */
static void log_input(void) {
    static fpv_input_status last;
    fpv_input_status in;
    memset(&in, 0, sizeof in);
    in.struct_size = sizeof in;
    if (fpv_input_get_status(&in) != FPV_OK) return;
    if (in.source == last.source && in.device_count == last.device_count && in.needs_setup == last.needs_setup &&
        strcmp(in.device_name, last.device_name) == 0)
        return;
    last = in;
    logf_("input: source %d (0 none, 1 radio, 2 gamepad, 3 keyboard), device \"%s\", %d device(s), needs setup %d", (int)in.source,
          in.device_name, in.device_count, in.needs_setup);
}

/* Logs the switches as Betaflight gets them, and its modes, when either changes: switch positions
 * in thirds (an analog AUX near a step must not flood the log), at most once a second; a change
 * held back is logged when the second is up. */
static void log_switches(const fpv_frame *f) {
    static int last_key = -1;
    static uint32_t last_modes = ~0u;
    static ULONGLONG last_at;
    int key = 0;
    for (int k = 4; k < 10; k++) key = key * 3 + (int)lrintf(f->channels[k]) + 1;
    uint32_t modes = f->flags & (FPV_DRONE_ARMED | FPV_DRONE_MODE_ANGLE | FPV_DRONE_MODE_HORIZON | FPV_DRONE_TURTLE);
    ULONGLONG now = GetTickCount64();
    if ((key == last_key && modes == last_modes) || now - last_at < 1000) return;
    last_key = key;
    last_modes = modes;
    last_at = now;
    logf_("switches: aux1 %.2f aux2 %.2f aux3 %.2f aux4 %.2f aux5 %.2f aux6 %.2f; armed %d angle %d horizon %d turtle %d",
          f->channels[4], f->channels[5], f->channels[6], f->channels[7], f->channels[8], f->channels[9],
          !!(modes & FPV_DRONE_ARMED), !!(modes & FPV_DRONE_MODE_ANGLE), !!(modes & FPV_DRONE_MODE_HORIZON),
          !!(modes & FPV_DRONE_TURTLE));
}

/* Keeps the Configurator address in the menu current. */
static void refresh_configurator(void) {
    fpv_configurator_info info;
    memset(&info, 0, sizeof info);
    info.struct_size = sizeof info;
    char text[64] = "";
    int ok = fpv_configurator_get_info(&info) == FPV_OK;
    g_cfg_clients = ok ? info.client_count : 0;
    if (ok && info.enabled && info.url[0])
        snprintf(text, sizeof text, "%s%s", info.url, info.client_count > 0 ? " (connected)" : "");
    if (strcmp(text, g_bridge.configurator) != 0) {
        memcpy(g_bridge.configurator, text, sizeof g_bridge.configurator);
        publish_menu();
    }
}

/* The camera angle the player chose instead of the preset's: the drone's own axes, tilted up. */
static void tilt_camera(const fpv_frame *f, fpv_camera *c) {
    static const float F0[3] = {0.0f, 1.0f, 0.0f}, U0[3] = {0.0f, 0.0f, 1.0f}, R0[3] = {1.0f, 0.0f, 0.0f};
    float F[3], U[3], R[3];
    rotate(f->rotation, F0, F);
    rotate(f->rotation, U0, U);
    rotate(f->rotation, R0, R);
    static int logged;
    if (!logged) {
        logged = 1;
        float deg = atan2f(dot3(c->forward, U), dot3(c->forward, F)) * 57.29578f;
        logf_("camera: the preset's uptilt measures %.1f deg (right axis agreement %.3f)", deg, dot3(c->right, R));
    }
    if (LIBFPV_MENU || g_opt[O_TILT] == 0) return; /* libfpv's own uptilt then */
    float t = (float)(g_opt[O_TILT] - 1) * 5.0f * 0.01745329f;
    float ct = cosf(t), st = sinf(t);
    for (int k = 0; k < 3; k++) {
        c->forward[k] = ct * F[k] + st * U[k];
        c->up[k] = -st * F[k] + ct * U[k];
        c->right[k] = R[k];
    }
}

static void publish_osd(const fpv_frame *f) {
    static uint32_t last = 0xFFFFFFFFu;
    /* Live and recorded OSD revisions are separate counters. A seek can
     * also land on a different recording with the same revision. */
    if (f->osd_revision == last && !memcmp(g_bridge.osd, f->osd, OSD_CELLS)) return;
    last = f->osd_revision;
    InterlockedIncrement(&g_bridge.osd_seq);
    MemoryBarrier();
    memcpy(g_bridge.osd, f->osd, OSD_CELLS);
    uint32_t rows = f->video_feed.osd_rows;
    g_bridge.osd_rows = rows >= 1 && rows <= FPV_OSD_ROWS ? rows : FPV_OSD_ROWS;
    MemoryBarrier();
    InterlockedIncrement(&g_bridge.osd_seq);
}

/* The analog field libfpv computed (fpv_video_feed.lines), boiled down for the overlay to
 * SIGNAL_BYTES per line: grain amplitude, sparkle density, picture (0 = all snow .. 255),
 * horizontal shift (signed, 127 = a quarter of the width), luma offset (128 = none). */
static void publish_signal(const fpv_frame *f, int gpu_signal) {
    static uint32_t last_field = 0xFFFFFFFFu;
    const fpv_video_feed *v = &f->video_feed;
    uint32_t n = v->line_count;
    if (gpu_signal || !(v->flags & FPV_VIDEO_FEED_NOISE) || v->system == FPV_VIDEO_DIGITAL || n == 0 || g_opt[O_SIGNAL_LOSS]) {
        last_field = 0xFFFFFFFFu;
        if (g_bridge.video_line_count != 0) {
            InterlockedIncrement(&g_bridge.video_seq);
            MemoryBarrier();
            g_bridge.video_line_count = 0;
            MemoryBarrier();
            InterlockedIncrement(&g_bridge.video_seq);
        }
        return;
    }
    if (v->field == last_field) return;
    last_field = v->field;
    if (n > MAX_SIGNAL_LINES) n = MAX_SIGNAL_LINES;
    InterlockedIncrement(&g_bridge.video_seq);
    MemoryBarrier();
    for (uint32_t i = 0; i < n; i++) {
        const uint8_t *t = v->lines + i * 8;
        uint8_t *o = g_bridge.video_lines + i * SIGNAL_BYTES;
        o[0] = t[0];                         /* grain (* 0.5) */
        o[1] = t[1];                         /* sparkle density, cubed */
        o[2] = t[3];                         /* picture, 0 = snow */
        float shift = ((t[4] << 8 | t[5]) / 65535.0f) * 0.5f - 0.25f; /* of the width */
        int s = (int)lrintf(shift * 4.0f * 127.0f);
        o[3] = (uint8_t)(int8_t)(s < -127 ? -127 : s > 127 ? 127 : s);
        o[4] = t[6];                         /* luma offset + 0.5 */
    }
    g_bridge.video_line_count = n;
    uint32_t pic = v->raster_height / 2;     /* a field carries every other line */
    g_bridge.video_picture_lines = pic > 0 && pic <= n ? pic : n;
    g_bridge.video_roll = v->roll;
    MemoryBarrier();
    InterlockedIncrement(&g_bridge.video_seq);
}

/* The drone's own props, motors and arms in the onboard camera's space, for the overlay to draw
 * where they really are: at a normal field of view only the tips of the front props reach into
 * the lower corners, at a wide one the motors and arms come into view too. The frame is rigid, so
 * only the rpm changes in flight; the overlay spins the blades itself every frame. */
static void project_props(const fpv_frame *f, const fpv_camera *c, ProjectedProps *out) {
    static const float F0[3] = {0.0f, 1.0f, 0.0f}, U0[3] = {0.0f, 0.0f, 1.0f}, R0[3] = {1.0f, 0.0f, 0.0f};
    float axis[3][3], off[3];
    rotate(f->rotation, R0, axis[0]);
    rotate(f->rotation, F0, axis[1]);
    rotate(f->rotation, U0, axis[2]);
    for (int k = 0; k < 3; k++) off[k] = f->position[k] - c->position[k];
#define TO_CAM(v, out) ((out)[0] = dot3((v), c->right), (out)[1] = dot3((v), c->up), (out)[2] = dot3((v), c->forward))
    for (int a = 0; a < 3; a++) TO_CAM(axis[a], out->prop_axes + a * 3);
    TO_CAM(off, out->prop_center);
    uint32_t broken = 0;
    for (int m = 0; m < 4; m++) {
        const fpv_motor_state *ms = &f->motors[m];
        float hub[3];
        for (int k = 0; k < 3; k++)
            hub[k] = off[k] + axis[0][k] * ms->position[0] + axis[1][k] * ms->position[1] + axis[2][k] * ms->position[2];
        TO_CAM(hub, out->prop_hubs + m * 4);
        /* spin_direction: +1 clockwise seen from above, which turns from forward toward right */
        out->prop_hubs[m * 4 + 3] = -ms->rpm * (ms->spin_direction < 0.0f ? -1.0f : 1.0f);
        if (ms->flags & FPV_MOTOR_PROP_BROKEN) broken |= 1u << m;
    }
#undef TO_CAM
    float fov = c->fov_y_degrees;
    if (fov < 1.0f) fov = 1.0f;
    if (fov > 150.0f) fov = 150.0f;
    out->prop_tan = tanf(fov * 0.00872665f);
    out->prop_radius = f->prop_radius;
    out->prop_blades = f->prop_blade_count >= 2 && f->prop_blade_count <= 6 ? f->prop_blade_count : 3;
    out->prop_ducted = f->prop_ducted;
    /* Bridge v16. Bit 31 marks a wing, bit 30 selects the GT, bit 29 turns off LEDs, bit 28 selects Santa.
     * Use the sampled frame for both live flight and historical replays. */
    if (f->flags & FPV_DRONE_CHUPITO) {
        memset(out->prop_hubs + 4, 0, 12 * sizeof(float));
        /* One pusher leaves the next two floats free for the left and right
         * servo positions in both the live and recorded bridge packets. */
        if (f->struct_size >= offsetof(fpv_frame, elevons) + sizeof f->elevons)
            memcpy(out->prop_hubs + 4, f->elevons, sizeof f->elevons);
        broken |= 0x80000000u;
        if (f->flags & FPV_DRONE_MOJITO_GT) broken |= 0x40000000u;
        if (f->flags & FPV_DRONE_WING_LEDS_OFF) broken |= 0x20000000u;
        if (f->flags & FPV_DRONE_SANTA_SLEIGH) {
            broken |= 0x10000000u;
            // The team has no rotating propeller. Use the sample clock so
            // all eight reindeer remain in step on pause, seek and replay.
            out->prop_hubs[6] = (f->flags & FPV_DRONE_WING_AIRBORNE) ? 1.f : 0.f;
            double steps = f->sim_time * 1.8;
            out->prop_hubs[7] = (float)(steps - floor(steps));
            // Lead the coach by approximately one team length of travel.
            // World angular velocity is available on replay and seeks too.
            // Keep the same smooth limit as SleighPath in drone_shape.h.
            if (out->prop_hubs[6]) {
                const float t = 10.11f / fmaxf(16.85f, f->speed_kmh / 3.6f);
                const float *w = f->angular_velocity;
                const float k = t / sqrtf(1.f + t*t*dot3(w, w)/(.62f*.62f));
                for (int j=0; j<3; ++j) out->prop_hubs[8+j] = k * dot3(w, axis[j]);
            }
        }
    }
    // Use spare high bits for the two compressed-X models. Keeping the
    // selection on the frame also handles replay over another live craft.
    if (!(f->flags & FPV_DRONE_CHUPITO) && (f->flags & FPV_DRONE_ERA)) {
        broken |= 1u << 27;
        if (f->flags & FPV_DRONE_ERA_NANO) broken |= 1u << 26;
    }
    out->prop_broken = broken;
}

static void publish_props(const fpv_frame *f, const fpv_camera *c) {
    /* FPV reflections need the frame dimensions even with the overlay props disabled.
     * The Rust overlay still honors O_PROPS independently. */
    int on = ((f->flags & FPV_DRONE_CHUPITO) || g_opt[O_PROPS] == 0 || g_bridge.drone_model) && f->struct_size >= offsetof(fpv_frame, prop_ducted) + sizeof f->prop_ducted &&
             f->prop_radius > 0.0f && finite3(c->forward);
    if (!on && g_bridge.prop_count == 0) return;
    InterlockedIncrement(&g_bridge.props_seq);
    MemoryBarrier();
    if (on) {
        ProjectedProps props;
        project_props(f, c, &props);
        memcpy((unsigned char *)&g_bridge + offsetof(FpvBridge, prop_tan), &props, sizeof props);
    }
    g_bridge.prop_count = on ? ((f->flags & FPV_DRONE_CHUPITO) ? 1 : 4) : 0;
    MemoryBarrier();
    InterlockedIncrement(&g_bridge.props_seq);
}

/* Hide the five-inch render model before a fast impact can reverse
 * the camera between game ticks. Test the existing finite probe discs in
 * their own moving frames. No change to collision or camera timing. */
static int approaching_surface(const fpv_frame *f) {
    if (f->prop_ducted || f->prop_radius < 0.060f || f->prop_radius > 0.0675f) return 0;
    for (uint32_t i = 0; i < g_plane_count; ++i) {
        const WorldPlane *p = &g_planes[i];
        float v[3], rel[3];
        for (int k = 0; k < 3; ++k) {
            v[k] = f->velocity[k] - p->velocity[k];
            rel[k] = f->position[k] - p->point[k];
        }
        float closing = -dot3(v, p->normal);
        if (closing < 3.f) continue;
        float gap = dot3(rel, p->normal);
        if (gap < 0.f || gap > 0.18f + 0.080f * closing) continue;
        float t = gap / closing;
        for (int k = 0; k < 3; ++k) rel[k] += t * v[k];
        float reach = p->radius + 0.18f;
        if (dot3(rel, rel) <= reach*reach) return 1;
    }
    return 0;
}

#include "replay.h"

static int ui_vk_from_key(int key); /* ui.c */

/* F1 explicitly cedes LOS to the overlay. F2/F3 remain flight controls,
 * and the game uses F5 through F10. Numeric and named keys obey the same rules. */
static int valid_overlay_key(int key) {
    return key != FPV_KEY_ESCAPE && key != FPV_KEY_F2 && key != FPV_KEY_F3 &&
           !(key >= FPV_KEY_F5 && key <= FPV_KEY_F10) && ui_vk_from_key(key) != 0;
}

HOST_API int fpvhost_parse_overlay_key(const char *text) {
    if (!text) return 0;
    while (*text == ' ' || *text == '\t' || *text == '\r' || *text == '\n') text++;
    size_t len = strlen(text);
    while (len > 0 && (text[len - 1] == ' ' || text[len - 1] == '\t' || text[len - 1] == '\r' || text[len - 1] == '\n'))
        len--;
    if (!len || len >= 32) return 0;
    char buf[32];
    memcpy(buf, text, len);
    buf[len] = 0;

    if ((buf[0] == 'F' || buf[0] == 'f') && len >= 2 && len <= 3) {
        int n = 0, digits = 1;
        for (size_t i = 1; i < len; i++) {
            if (buf[i] < '0' || buf[i] > '9') { digits = 0; break; }
            n = n * 10 + (buf[i] - '0');
        }
        if (digits && n >= 1 && n <= 12) {
            int key = FPV_KEY_F1 + n - 1;
            return valid_overlay_key(key) ? key : 0;
        }
    }
    if (ascii_strcasecmp(buf, "Insert") == 0) return FPV_KEY_INSERT;
    if (ascii_strcasecmp(buf, "Delete") == 0) return FPV_KEY_DELETE;
    if (ascii_strcasecmp(buf, "PageUp") == 0 || ascii_strcasecmp(buf, "Page_Up") == 0) return FPV_KEY_PAGE_UP;
    if (ascii_strcasecmp(buf, "PageDown") == 0 || ascii_strcasecmp(buf, "Page_Down") == 0) return FPV_KEY_PAGE_DOWN;

    if (len <= 4) {
        int code = 0;
        for (size_t i = 0; i < len; i++) {
            if (buf[i] < '0' || buf[i] > '9') return 0;
            code = code * 10 + (buf[i] - '0');
        }
        return valid_overlay_key(code) ? code : 0;
    }
    return 0;
}

static void overlay_key_name(int key, char *out, size_t n) {
    if (key >= FPV_KEY_F1 && key <= FPV_KEY_F12) {
        snprintf(out, n, "F%d", key - FPV_KEY_F1 + 1);
        return;
    }
    switch (key) {
    case FPV_KEY_INSERT: snprintf(out, n, "Insert"); return;
    case FPV_KEY_DELETE: snprintf(out, n, "Delete"); return;
    case FPV_KEY_PAGE_UP: snprintf(out, n, "PageUp"); return;
    case FPV_KEY_PAGE_DOWN: snprintf(out, n, "PageDown"); return;
    case FPV_KEY_HOME: snprintf(out, n, "Home"); return;
    case FPV_KEY_END: snprintf(out, n, "End"); return;
    case FPV_KEY_BACKSPACE: snprintf(out, n, "Backspace"); return;
    case FPV_KEY_TAB: snprintf(out, n, "Tab"); return;
    case FPV_KEY_ENTER: snprintf(out, n, "Enter"); return;
    case FPV_KEY_SPACE: snprintf(out, n, "Space"); return;
    case FPV_KEY_LEFT: snprintf(out, n, "Left"); return;
    case FPV_KEY_RIGHT: snprintf(out, n, "Right"); return;
    case FPV_KEY_UP: snprintf(out, n, "Up"); return;
    case FPV_KEY_DOWN: snprintf(out, n, "Down"); return;
    default:
        if ((key >= 'A' && key <= 'Z') || (key >= '0' && key <= '9')) snprintf(out, n, "%c", key);
        else snprintf(out, n, "key %d", key);
        return;
    }
}

/* libfpv owns settings.json. Apply the INI override after the full profile loads. */
static void apply_ini_overlay_key(void) {
    char raw[128];
    size_t n = setting_text("overlay_key", raw, sizeof raw);
    g_overlay_key = n && n < 63 ? fpvhost_parse_overlay_key(raw) : 0;
    if (n && !g_overlay_key) logf_("overlay_key: unsupported or reserved key, ignoring override");
    if (g_overlay_key) {
        fpv_overlay_set_toggle_key(g_overlay_key);
    } else if (!setting_int("settings_key_f4", 0)) {
        fpv_overlay_set_toggle_key(FPV_KEY_F4);
        setting_save("settings_key_f4", "1");
    }
}

/* libfpv writes one setting per line. Don't stop at 64 KiB in a large profile. */
static int read_lib_setting(const char *key, char *value, size_t size) {
#ifdef _WIN32
    wchar_t dir[MAX_PATH * 2], path[MAX_PATH * 2];
    if (!MultiByteToWideChar(CP_UTF8, 0, g_bridge.data_dir, -1, dir, MAX_PATH * 2)) return 0;
    if (swprintf(path, MAX_PATH * 2, L"%ls\\settings.json", dir) < 0) return 0;
    FILE *f = _wfopen(path, L"rb");
#else
    char path[PATH_MAX];
    if (!join_path(path, sizeof path, g_bridge.data_dir, "settings.json")) return 0;
    FILE *f = fopen(path, "rb");
#endif
    if (!f) return 0;
    char line[1024];
    int ok = 0;
    while (fgets(line, sizeof line, f)) {
        const char *p = strstr(line, key);
        if (!p) continue;
        p += strlen(key);
        p += strspn(p, " \t");
        if (*p++ != ':') continue;
        p += strspn(p, " \t");
        int quoted = *p == '"';
        if (quoted) p++;
        size_t len = strcspn(p, quoted ? "\"" : ",} \t\r\n");
        if (len < size && p[len] && (!quoted || p[len] == '"')) {
            memcpy(value, p, len);
            value[len] = 0;
            ok = 1;
        }
        break;
    }
    fclose(f);
    return ok;
}

#include "ui.c"

/* With libfpv's own window, it owns the settings it has itself (the quad, camera, rates, sound,
 * where you hear from); ours are only the ones it lacks. */
static int host_option(int i) {
    return !LIBFPV_MENU || i == O_RATES || i == O_VIDEO || i == O_ASPECT || i == O_OSD || i == O_TONE || i == O_PROPS ||
           i == O_SIGNAL_LOSS || i == O_CONFIGURATOR || i == O_PHYSICS || i == O_PILOT_GEAR || i == O_WAR_MODE ||
           i == O_NPC_REACTIONS;
}

/* A plane on a thing moving 10 m/s along x, probed 50 ms ago: its disc and pose must be 0.5 m on.
 * Then one turning about Z at +1 and -1 rad/s: after 50 ms the disc at (1, 0, 0) is at
 * (cos 0.05, +-sin 0.05, 0) and the pose's yaw has turned by 0.05 the same way. */
static void moving_self_check(void) {
    double now = qpc_us();
    /* No rotation known (zero quaternion, no turn): the pose must come out as identity. */
    WorldPlane p = {{0.0f, 0.0f, 0.0f}, {0.0f, 0.0f, 1.0f}, 0.2f, 7, {0.0f, 0.0f, 0.0f}, {10.0f, 0.0f, 0.0f},
                    {0.0f, 0.0f, 0.0f, 0.0f}, {0.0f, 0.0f, 0.0f}};
    g_base[0] = p;
    g_base_count = 1;
    g_world_us = (uint64_t)(now - 50000.0);
    g_have_world = 1;
    advance_world(now);
    float x = g_planes[0].point[0];
    static const float o[3] = {0.5f, 0.0f, 1.0f}, down[3] = {0.0f, 0.0f, -1.0f};
    fpv_raycast_hit_ex hx = {0};
    hx.struct_size = sizeof hx;
    int got = raycast_ex(NULL, o, down, 2.0f, &hx);
    int ok = fabsf(x - 0.5f) < 0.01f && got && hx.flags == FPV_RAYCAST_HIT_POSE && fabsf(hx.object_position[0] - 0.5f) < 0.01f &&
             hx.object_rotation[3] == 1.0f;
    for (int c = 0; c < 2; c++) {
        float spin = c ? -1.0f : 1.0f, yaw0 = c ? -0.5f : 0.0f;
        WorldPlane t = {{1.0f, 0.0f, 0.0f}, {0.0f, 0.0f, 1.0f}, 0.2f, 8, {0.0f, 0.0f, 0.0f}, {0.0f, 0.0f, 0.0f},
                        {0.0f, 0.0f, sinf(0.5f * yaw0), cosf(0.5f * yaw0)}, {0.0f, 0.0f, spin}};
        g_base[0] = t;
        advance_world(now);
        const float *pt = g_planes[0].point;
        float ex = cosf(0.05f), ey = spin * sinf(0.05f);
        float o2[3] = {ex, ey, 1.0f};
        fpv_raycast_hit_ex h2 = {0};
        h2.struct_size = sizeof h2;
        int got2 = raycast_ex(NULL, o2, down, 2.0f, &h2);
        float yaw = 2.0f * atan2f(h2.object_rotation[2], h2.object_rotation[3]);
        ok = ok && fabsf(pt[0] - ex) < 1e-3f && fabsf(pt[1] - ey) < 1e-3f && fabsf(pt[2]) < 1e-3f && got2 &&
             h2.flags == FPV_RAYCAST_HIT_POSE && fabsf(yaw - (yaw0 + 0.05f * spin)) < 1e-3f;
    }
    g_base_count = g_plane_count = 0;
    g_world_us = 0;
    g_have_world = 0;
    logf_("moving surfaces %s, self-check %s", g_moving_surfaces ? "on" : "off", ok ? "ok" : "FAILED");
}

/* ---------------------------------------------------------------------------------------------
 * War mode (larpfpv.ini war_mode, F4): the drone is always the war drone, libfpv's Nomade 7" made
 * 25% heavier (a 235 g payload on the frame, inertia up with it); the mod sets it off on vehicles
 * and people (mod/src/war.rs). The quad the player flew before is kept in larpfpv.ini
 * (war_previous_preset) and comes back when war mode is turned off.
 * ------------------------------------------------------------------------------------------- */
#define WAR_PRESET "larpfpv-war-7"
#ifdef __linux__
#define FPV_SETTINGS_HINT "Ctrl+4"
#else
#define FPV_SETTINGS_HINT "F4"
#endif
/* libfpv's nomade-7.json (v1.5.4) with: frame mass 0.27 -> 0.505 kg (all-up 0.94 -> 1.175 kg, +25%),
 * invInertia / 1.25 (inertia up with the mass), its own name. */
static const char WAR_PRESET_JSON[] =
    "{\n"
    "    \"version\": 1,\n"
    "    \"name\": \"War drone (7\\\" heavy)\",\n"
    "    \"fileName\": \"" WAR_PRESET "\",\n"
    "    \"buildIn\": false,\n"
    "    \"description\": \"LarpFPV war mode: the Nomade 7\\\" carrying a 235 g payload, 25% heavier (about 1.18 kg). "
    "It explodes when it hits a vehicle or a person. Turn war mode off in " FPV_SETTINGS_HINT " to fly the other quads.\",\n"
    "    \"frameDragArea\": { \"x\": 0.012, \"y\": 0.015, \"z\": 0.012 },\n"
    "    \"frameDragConstant\": 1.2,\n"
    "    \"rotorDragFactor\": 0.6,\n"
    "    \"electronicsPower\": 9.0,\n"
    "    \"mass\": 0.505,\n"
    "    \"invInertia\": { \"x\": 176.0, \"y\": 104.0, \"z\": 176.0 },\n"
    "    \"gyroBaseNoiseAmp\": 0.005,\n"
    "    \"gyrobaseNoiseFreq\": 180.0,\n"
    "    \"frameHarmonic1Amp\": 0.02,\n"
    "    \"frameHarmonic1Freq\": 150.0,\n"
    "    \"frameHarmonic2Amp\": 0.005,\n"
    "    \"frameHarmonic2Freq\": 300.0,\n"
    "    \"minPropWashSpeed\": 1.0,\n"
    "    \"maxPropWashSpeed\": 16.0,\n"
    "    \"propWashAngleOfAttack\": 0.1,\n"
    "    \"propWashFactor\": 1.2,\n"
    "    \"maxGroundEffectDist\": 0.45,\n"
    "    \"motor1Pos\": { \"x\": 0.1114, \"y\": 0.006, \"z\": -0.1114 },\n"
    "    \"motor2Pos\": { \"x\": 0.1114, \"y\": 0.006, \"z\": 0.1114 },\n"
    "    \"motor3Pos\": { \"x\": -0.1114, \"y\": 0.006, \"z\": -0.1114 },\n"
    "    \"motor4Pos\": { \"x\": -0.1114, \"y\": 0.006, \"z\": 0.1114 },\n"
    "    \"motorVariance\": { \"x\": 0.99, \"y\": 0.995, \"z\": 0.985, \"w\": 1.0 },\n"
    "    \"motor\": \"Generic 2806.5 1300kV\",\n"
    "    \"propeller\": \"Generic 7x3.5x3\",\n"
    "    \"battery\": \"Generic 6S1P 4200mAh Li-ion\",\n"
    "    \"vtx\": \"TBS Unify Pro32 HV (1 W)\",\n"
    "    \"vtxAntennaShadowDb\": 10.0,\n"
    "    \"soundMaxRpm\": 25000.0,\n"
    "    \"camera\": { \"model\": \"Caddx Ratel 2\", \"uptiltDeg\": 20.0 }\n"
    "}\n";

/* Before libfpv starts (it reads its preset folder then): writes the war drone's file into
 * <libfpv data>\presets\quad, when it is missing or differs. */
static void write_war_preset(void) {
    static char old[8192];
    size_t n = 0;
#ifdef _WIN32
    wchar_t dir[MAX_PATH * 2], path[MAX_PATH * 2];
    MultiByteToWideChar(CP_UTF8, 0, g_bridge.data_dir, -1, dir, MAX_PATH * 2);
    CreateDirectoryW(dir, NULL);
    wcscat(dir, L"\\presets");
    CreateDirectoryW(dir, NULL);
    wcscat(dir, L"\\quad");
    CreateDirectoryW(dir, NULL);
    _snwprintf(path, MAX_PATH * 2, L"%ls\\" WAR_PRESET L".json", dir);
    FILE *f = _wfopen(path, L"rb");
#else
    char dir[PATH_MAX], path[PATH_MAX];
    if (!join_path(dir, sizeof dir, g_bridge.data_dir, "presets/quad") || !make_dirs(dir) ||
        !join_path(path, sizeof path, dir, WAR_PRESET ".json")) {
        logf_("war mode: cannot open presets/quad");
        return;
    }
    FILE *f = fopen(path, "rb");
#endif
    if (f) {
        n = fread(old, 1, sizeof old - 1, f);
        fclose(f);
    }
    old[n] = 0;
    if (strcmp(old, WAR_PRESET_JSON) == 0) return;
#ifdef _WIN32
    f = _wfopen(path, L"wb");
#else
    f = fopen(path, "wb");
#endif
    if (f) {
        fwrite(WAR_PRESET_JSON, 1, sizeof WAR_PRESET_JSON - 1, f);
        fclose(f);
        logf_("war mode: wrote the war drone's preset (%s.json)", WAR_PRESET);
    } else {
        logf_("war mode: could not write the war drone's preset (%s.json)", WAR_PRESET);
    }
}

/* The selected aircraft ID in libfpv's settings.json. */
static int current_preset(char *out, size_t n) {
    return read_lib_setting("\"preset\"", out, n);
}

/* The quad to fly after war mode: the one kept when it started. */
static void war_previous(char *out, size_t n) {
    setting_text("war_previous_preset", out, n);
    if (!out[0] || strcmp(out, WAR_PRESET) == 0) snprintf(out, n, "freestyler-5");
}

static void sync_wing_controls(void) {
    if (on_wing()) {
        /* The explicit aircraft choice wins over the quad-only override. */
        g_pending &= ~((1u << O_WAR_MODE) | (1u << O_PHYSICS) | (1u << O_RATES));
        if (g_opt[O_WAR_MODE]) {
            g_opt[O_WAR_MODE] = 0;
            setting_save("war_mode", "0");
            publish_menu();
        }
        logf_("%s: INAV fixed-wing, arm at idle then 30%% throttle to launch", g_active_preset);
    }
    ui_publish_actions();
}

/* Prefer the selected wing. For a quad, preserve the previous war-mode override and restore behaviour. */
static const char *war_spawn_preset(void) {
    static char name[128];
    char now[128] = "";
    int known = current_preset(now, sizeof now);
    if (known && is_wing_preset(now)) return NULL;
    if (g_opt[O_WAR_MODE]) {
        if (known && strcmp(now, WAR_PRESET) != 0) {
            setting_save("war_previous_preset", now);
        }
        return WAR_PRESET;
    }
    if (known && strcmp(now, WAR_PRESET) == 0) {
        war_previous(name, sizeof name);
        return name;
    }
    return NULL;
}

/* War mode turned on or off, or the player picked another quad in libfpv's window while it is
 * on: the drone flying now becomes the right one. Without a drone, the next one is (spawn). */
static void war_apply(void) {
    const char *want = war_spawn_preset();
    if (!want || !g_drone) return;
    fpv_result r = fpv_drone_set_preset(g_drone, want);
    logf_("war mode %s: the drone is now \"%s\": %s", g_opt[O_WAR_MODE] ? "on" : "off", want,
          r == FPV_OK ? "ok" : fpv_last_error());
    if (r == FPV_OK) note_preset_switched(want);
}

static void sync_preset_rates(void) {
    char now[128];
    if (!current_preset(now, sizeof now)) return;
    if (g_active_preset_known && strcmp(now, g_active_preset) == 0) return;
    int had_prev = g_active_preset_known;
    snprintf(g_active_preset, sizeof g_active_preset, "%s", now);
    g_active_preset_known = 1;
    sync_wing_controls();
    if (had_prev) rates_on_switch();
}

/* About once a second in war mode: libfpv's window may have switched to another quad. */
static void war_keep(void) {
    char now[128];
    if (!g_opt[O_WAR_MODE] || !g_drone || !current_preset(now, sizeof now) || strcmp(now, WAR_PRESET) == 0) return;
    logf_("war mode: \"%s\" was picked; war mode flies the war drone only (turn war mode off in " FPV_SETTINGS_HINT " for other quads)", now);
    war_apply();
}

static int init_libfpv(void) {
    /* Upstream's ABI number alone cannot distinguish our custom prop fields
     * from 1.5.4's. Check the pair before passing any versioned structures. */
    if (fpv_abi_version() != LIBFPV_ABI_VERSION || strcmp(fpv_version_string(), LIBFPV_VERSION_STRING)) {
        logf_("libfpv version mismatch: built for %s, loaded %s", LIBFPV_VERSION_STRING, fpv_version_string());
        set_message("libfpv mismatch. Reinstall the full LarpFPV mods folder.");
        return 0;
    }
    fpv_global_config cfg;
    fpv_global_config_defaults(&cfg);
    cfg.data_dir = g_bridge.data_dir;
    /* The game: X east (right), Y north (forward), Z up, metres. */
    cfg.coords.right = FPV_AXIS_POS_X;
    cfg.coords.up = FPV_AXIS_POS_Z;
    cfg.coords.forward = FPV_AXIS_POS_Y;
    cfg.coords.units_per_meter = 1.0f;
    cfg.log = on_libfpv_log;
    cfg.log_level = FPV_LOG_INFO;
    /* For testing beside a running game: other ports. */
    const char *cport = getenv("FPVHOST_CONFIGURATOR_PORT");
#ifdef _WIN32
    const char *rport = getenv("FPVHOST_RELAY_PORT");
    if (cport && atoi(cport) > 0) cfg.configurator_port = g_cfg_port = atoi(cport);
    if (rport && atoi(rport) > 0) g_relay_port = atoi(rport);
#else
    if (cport && atoi(cport) > 0 && atoi(cport) <= 65535) cfg.configurator_port = atoi(cport);
#endif
    /* We do not draw the fisheye post-process, so keep the plain field of view. */
    /* A recorded position must never drive live world probes or NPC reactions. */
    cfg.flags = FPV_INIT_NO_LENS_DISTORTION | FPV_INIT_VIDEO_FEED | FPV_INIT_NO_PLAYBACK;
#ifdef __linux__
    /* PengVIn's offline loader supplies an empty title image. Keep automated
     * sessions isolated from physical controllers and the Configurator port. */
    if (g_host && !g_host->title_base && !g_host->title_image_size && !g_host->title_timestamp)
        cfg.flags |= FPV_INIT_NO_DEVICE_INPUT | FPV_INIT_NO_CONFIGURATOR;
#endif
    cfg.host_name = "larp-fpv";
    cfg.host_title = "LarpFPV";
    cfg.host_build = FPVHOST_VERSION;
    cfg.host_url = "https://github.com/Printathan/LarpFPV";
    note_new_quads();
    write_war_preset();
    fpv_result r = fpv_global_init(&cfg);
    if (r != FPV_OK) {
        char text[160];
        snprintf(text, sizeof text, "libfpv did not start: %s", fpv_last_error());
        logf_("%s", text);
        set_message(text);
        return 0;
    }
    load_wind_switch();
    fpv_world_set_raycast_callback_ex(raycast_ex, NULL);
    fpv_material grip = {MOVING_RESTITUTION, MOVING_FRICTION, 0};
    if (fpv_material_set(MOVING_MATERIAL, &grip) != FPV_OK) logf_("moving surface material: %s", fpv_last_error());
    /* The player's choice: nothing breaks and the battery never runs down (battery_drain = 1 in
     * larpfpv.ini lets it, applied with the physics option below). */
    fpv_sim_set_options(fpv_sim_get_options() | FPV_SIM_NO_DAMAGE | FPV_SIM_NO_BATTERY_DRAIN);
    start_audio();
    load_settings();
    moving_self_check();
    for (int i = 0; i < O_COUNT; i++)
        if (host_option(i)) apply_option(i, 0);
    apply_radio_only();
    if (LIBFPV_MENU && !setting_int("libfpv_menu_volumes", 0)) {
        /* Once: the calmer volumes from our menu, which libfpv's sliders then show and change. */
        apply_option(O_MOTOR_VOL, 0);
        apply_option(O_BEEP_VOL, 0);
        apply_option(O_WIND_VOL, 0);
        setting_save("libfpv_menu_volumes", "1");
    }
    if (LIBFPV_MENU) apply_ini_overlay_key();
    if (LIBFPV_MENU) seed_new_quads();
    else seed_osd();
    g_active_preset_known = current_preset(g_active_preset, sizeof g_active_preset);
    sync_wing_controls();
    refresh_configurator();
    /* libfpv's websocket now sends each reply whole (patches/betaflightext-0001), so the
     * Configurator connects straight to the address libfpv's window shows; the recording relay
     * is only for our own menu's link. */
#ifdef _WIN32
    if (!LIBFPV_MENU) start_relay();
#endif
    publish_menu();
    logf_("libfpv %s started, data in %s; %u presets", fpv_version_string(), g_bridge.data_dir, fpv_preset_count());
    for (uint32_t i = 0; i < fpv_preset_count(); i++) logf_("  preset: %s", fpv_preset_name(i));
    log_input();
    return 1;
}

static void spawn(void) {
    retire_track();
    g_parked = 0;
    fpv_input_clear_channels(); /* the pilot's radio, if a parked drone had idle sticks */
    if (g_drone) {
        fpv_drone_delete(g_drone);
        g_drone = NULL;
    }
    g_ground = g_bridge.ground;
    memcpy(g_bridge.position, g_bridge.spawn, sizeof g_bridge.position);
    memset(g_bridge.velocity, 0, sizeof g_bridge.velocity);
    g_have_world = 0;
    g_base_count = 0;
    read_world(); /* the mod publishes the spawn's surroundings before it asks */
    advance_world(qpc_us());
    fpv_drone_desc desc;
    fpv_drone_desc_defaults(&desc);
    memcpy(desc.position, g_bridge.spawn, sizeof desc.position);
    float h = g_bridge.heading * 0.5f;
    desc.rotation[0] = 0.0f;
    desc.rotation[1] = 0.0f;
    desc.rotation[2] = sinf(h);
    desc.rotation[3] = cosf(h);
    memcpy(desc.pilot_position, g_bridge.spawn, sizeof desc.pilot_position);
    memcpy(g_bridge.rotation, desc.rotation, sizeof g_bridge.rotation);
    desc.preset = LIBFPV_MENU ? war_spawn_preset() : preset_name(g_opt[O_PRESET]); /* NULL: libfpv's last choice */
    /* FPVHOST_FAIL_SPAWN=1: every take-off fails, to test the mod's way back from it. */
    const char *fail = getenv("FPVHOST_FAIL_SPAWN");
    int forced = fail && atoi(fail) > 0;
    fpv_result r = forced ? FPV_ERROR_INVALID_ARGUMENT : fpv_drone_create(&desc, &g_drone);
    if (r != FPV_OK && !forced) {
        logf_("preset \"%s\" refused (%s); using the last or default preset", desc.preset, fpv_last_error());
        desc.preset = NULL;
        r = fpv_drone_create(&desc, &g_drone);
    }
    if (r != FPV_OK) {
        /* No drone now (the last one was deleted above): READY, so the mod ends the flight it
         * started and the next F2 takes off afresh rather than "flying on" a drone that is gone. */
        char text[160];
        snprintf(text, sizeof text, "the drone could not be created: %s", forced ? "FPVHOST_FAIL_SPAWN is set" : fpv_last_error());
        logf_("%s", text);
        set_message(text);
        g_drone = NULL;
        InterlockedExchange(&g_bridge.state, STATE_READY);
        return;
    }
    fpv_drone_repair(g_drone); /* a full pack, which then never drains */
    if (!LIBFPV_MENU) fpv_set_view(g_opt[O_HEAR] ? FPV_VIEW_PILOT : FPV_VIEW_FPV);
    logf_("drone spawned at (%.2f, %.2f, %.2f) heading %.3f, ground %.2f", g_bridge.spawn[0], g_bridge.spawn[1],
          g_bridge.spawn[2], g_bridge.heading, g_ground);
    set_message("flying");
    InterlockedExchange(&g_bridge.state, STATE_FLYING);
    fpv_replay_set_available(1);
}

/* Upright where it is, at its current heading, lifted a little clear of what it lay on. */
static void flip(void) {
    if (!g_drone || g_bridge.track.mode == REPLAY_GOGGLES || g_bridge.track.mode == REPLAY_FREE) return;
    float at[3] = {g_bridge.position[0], g_bridge.position[1], g_bridge.position[2] + 0.3f};
    InterlockedIncrement(&g_bridge.hazard_seq);
    fpv_result r = fpv_drone_reset(g_drone, at, NULL);
    logf_("flipped upright at (%.2f, %.2f, %.2f): %s", at[0], at[1], at[2], r == FPV_OK ? "ok" : fpv_last_error());
}

/* F2 tapped in flight: the drone disarms on idle sticks (see host_thread), goes silent and falls
 * to rest, until it flies on. */
static void park(void) {
    retire_track();
    if (!g_drone || g_parked) return;
    g_parked = 1;
    logf_("drone parked at (%.2f, %.2f, %.2f): idle sticks, silent", g_bridge.position[0], g_bridge.position[1],
          g_bridge.position[2]);
    set_message("parked");
    InterlockedExchange(&g_bridge.state, STATE_PARKED);
}

/* F2 tapped while parked: flies on from where it came to rest, with the world the mod just found
 * there. The pilot's radio is back: it arms as its arm switch says. */
static void resume(void) {
    if (!g_drone || !g_parked) return;
    g_parked = 0;
    fpv_input_clear_channels();
    g_have_world = 0;
    g_base_count = 0;
    read_world();
    advance_world(qpc_us());
    logf_("drone flies on from (%.2f, %.2f, %.2f)", g_bridge.position[0], g_bridge.position[1], g_bridge.position[2]);
    set_message("flying");
    InterlockedExchange(&g_bridge.state, STATE_FLYING);
    fpv_replay_set_available(1);
}

static void despawn(void) {
    retire_track();
    g_parked = 0;
    fpv_input_clear_channels();
    if (g_drone) {
        fpv_drone_delete(g_drone);
        g_drone = NULL;
        logf_("drone removed after %ld camera writes", (long)g_bridge.writes);
    }
    set_message("ready");
    InterlockedExchange(&g_bridge.state, STATE_READY);
}

/* The speed of the first plane of moving thing `object` (0 if none). */
static float surface_speed(uint32_t object) {
    for (uint32_t i = 0; object && i < g_plane_count; i++)
        if (g_planes[i].object == object) return sqrtf(dot3(g_planes[i].velocity, g_planes[i].velocity));
    return 0.0f;
}

/* Logs when the drone settles on or leaves a moving thing (0.25 m under it): to ride along, its
 * speed must come to match the surface's. */
static void log_riding(const fpv_frame *f) {
    static uint32_t on;
    static const float down[3] = {0.0f, 0.0f, -1.0f};
    fpv_raycast_hit hit;
    int i = cast(f->position, down, 0.25f, &hit);
    uint32_t object = i >= 0 ? g_planes[i].object : 0;
    float drone = sqrtf(dot3(f->velocity, f->velocity));
    if (object != on && on) logf_("left moving surface object %u (drone %.1f m/s)", on, drone);
    if (object && object != on)
        logf_("on moving surface object %u at %.1f m/s (drone %.1f m/s)", object, surface_speed(object), drone);
    on = object;
    /* While riding, 4 times a second: where the drone sits on the thing and how it moves against
     * it, in the thing's own axes (x right, y forward, z up), to tell a slide from a hop. */
    static double next_us;
    double now = qpc_us();
    if (!object || now < next_us) return;
    next_us = now + 250000.0;
    const WorldPlane *p = &g_planes[i];
    const float *q = p->rotation;
    int known = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3] >= 0.25f;
    float inv[4] = {-q[0], -q[1], -q[2], q[3]};
    static const float identity[4] = {0.0f, 0.0f, 0.0f, 1.0f};
    float rel[3] = {f->position[0] - p->origin[0], f->position[1] - p->origin[1], f->position[2] - p->origin[2]};
    float dv[3] = {f->velocity[0] - p->velocity[0], f->velocity[1] - p->velocity[1], f->velocity[2] - p->velocity[2]};
    float lp[3], lv[3];
    rotate(known ? inv : identity, rel, lp);
    rotate(known ? inv : identity, dv, lv);
    float thr = 0.25f * (f->motors[0].command + f->motors[1].command + f->motors[2].command + f->motors[3].command);
    logf_("riding %u: at (%.2f, %.2f, %.2f) on it, slip (%.2f, %.2f, %.2f) m/s, gap %.3f m, its speed %.1f m/s turn %.2f rad/s, "
          "armed %u throttle %.2f",
          object, lp[0], lp[1], lp[2], lv[0], lv[1], lv[2], hit.distance, sqrtf(dot3(p->velocity, p->velocity)),
          sqrtf(dot3(p->angular, p->angular)), (f->flags & FPV_DRONE_ARMED) ? 1u : 0u, thr);
}

#ifdef _WIN32
static LONGLONG host_counter(void) {
    LARGE_INTEGER v;
    QueryPerformanceCounter(&v);
    return v.QuadPart;
}

static DWORD WINAPI host_thread(void *arg) {
#else
#define host_counter monotonic_us
static void *host_thread(void *arg) {
#endif
    (void)arg;
    if (!init_libfpv()) {
        InterlockedExchange(&g_bridge.state, STATE_FAILED);
        return 0;
    }
    set_message("ready");
    InterlockedExchange(&g_bridge.state, STATE_READY);

    /* B on an Xbox pad, Circle on a PlayStation one: flip upright, like F3. (libfpv's own
     * gamepad layout is patched to leave that button free; X / Square switches flight mode.) */
    enum { CONTROL_FLIP = 1 };
    fpv_control_desc controls[1] = {{sizeof(fpv_control_desc), CONTROL_FLIP, "larpfpv.flip_upright", "Flip upright",
                                     FPV_CONTROL_INSTANT, 0, FPV_GAMEPAD_EAST}};
    if (fpv_controls_set(controls, 1) != FPV_OK) logf_("game controls: %s", fpv_last_error());

#ifdef _WIN32
    HANDLE timer = CreateWaitableTimerExW(NULL, NULL, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS);
    if (!timer) timeBeginPeriod(1);
    LARGE_INTEGER qpc_freq;
    QueryPerformanceFrequency(&qpc_freq);
    const LONGLONG freq = qpc_freq.QuadPart;
    CoInitializeEx(NULL, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE); /* for ShellExecute */
#else
    const LONGLONG freq = 1000000;
    atomic_store(&g_ui_ready, true);
#endif
    LONGLONG last = host_counter(), next_due = last;
    static fpv_frame frame;
    uint32_t ticks = 0, idle_ticks = 0;

    for (;;) {
#ifndef _WIN32
        if (atomic_load(&g_stopping)) break;
#endif
        LONG req = g_bridge.request;
        if (req != g_bridge.done) {
            MemoryBarrier();
            if (g_bridge.command == CMD_SPAWN) spawn();
            else if (g_bridge.command == CMD_DESPAWN) despawn();
            else if (g_bridge.command == CMD_FLIP) flip();
            else if (g_bridge.command == CMD_PARK) park();
            else if (g_bridge.command == CMD_RESUME) resume();
            InterlockedExchange(&g_bridge.done, req);
        }
        uint32_t flips = 0;
        fpv_control_poll(CONTROL_FLIP, &flips);
        if (flips && g_drone && !g_parked) flip();
        LONG opt = g_bridge.opt_request;
        if (opt != g_bridge.opt_done) {
            MemoryBarrier();
            change_option(g_bridge.opt_index, g_bridge.opt_delta);
            InterlockedExchange(&g_bridge.opt_done, opt);
        }
        apply_pending();
        if (LIBFPV_MENU) ui_poll_actions();
        if (++idle_ticks % 100 == 0) {
            apply_wind();
            refresh_configurator();
            if (LIBFPV_MENU) {
                seed_new_quads();
                sync_preset_rates();
            }
            log_input();
            if (idle_ticks % 500 == 0) war_keep();
        }
        hold_disarmed();

        LONGLONG now = host_counter();
        float dt = (float)(now - last) / (float)freq;
        last = now;
        /* The game's pause menu (or a loading screen) pauses the drone; it flies on after. */
        if (g_drone) {
            uint32_t alive = g_bridge.game_alive;
            uint32_t now_ms = (uint32_t)(now * 1000 / freq);
            /* The mod writes 0 itself for the pause menu; a stale value means its scripts stopped
             * (a loading screen). Signed: its stamp is odd (never 0), so it can be 1 ms ahead of
             * this clock, which unsigned read as stale and paused the drone for a moment. */
            if (g_wait_for_world && g_bridge.world_seq != g_before_stop && !(g_bridge.world_seq & 1)) {
                read_world();
                advance_world(qpc_us());
                g_wait_for_world = 0;
            }
            int paused = g_wait_for_world || alive == 0 || (int32_t)(now_ms - alive) > 300;
            if (paused != fpv_is_paused()) {
                fpv_set_paused(paused);
                logf_("game %s: drone %s", paused ? "paused" : "running", paused ? "paused" : "flying again");
            }
        } else if (fpv_is_paused()) {
            fpv_set_paused(0);
        }
        if (g_drone) {
            /* Parked: idle sticks, arm switch off, fresher than libfpv's 0.5 s, so the radio or
             * pad cannot reach the drone. Count 0: every channel at its idle value. */
            static const float idle[1] = {0.0f};
            if (g_parked) fpv_input_set_channels(idle, 0);
            /* Surface and riding state belongs to the paused live drone.
             * Do not advance it for the duration of a recording. */
            int watching = g_bridge.track.mode == REPLAY_GOGGLES || g_bridge.track.mode == REPLAY_FREE;
            if (!watching) read_world();
            double tick_us = (double)now * 1e6 / (double)freq;
            if (!watching) advance_world(tick_us);
            if (LIBFPV_MENU) {
                /* The mod's view: libfpv's "Hear the drone from: Auto" hears the drone onboard on
                 * the drone's camera and from the pilot on the game's own camera (F1). */
                static uint32_t view_set;
                uint32_t view = g_bridge.view ? 1u : 0u;
                if (view != view_set) {
                    view_set = view;
                    fpv_set_view(view ? FPV_VIEW_PILOT : FPV_VIEW_FPV);
                    logf_("view: %s", view ? "outside (pilot)" : "FPV");
                }
            }
            frame.struct_size = sizeof frame;
            /* The first tick after a spawn can come back before the simulation has a pose. */
            int have_frame = fpv_drone_tick(g_drone, dt, &frame) == FPV_OK;
            int sleigh = have_frame && (frame.flags & FPV_DRONE_SANTA_SLEIGH);
            int audible = sleigh && !g_parked && !(frame.flags & (FPV_DRONE_SANTA_MUTED | FPV_DRONE_PAUSED)) &&
                           (!(frame.flags & FPV_DRONE_REPLAY) || frame.recorded_speed > 0.f);
            santa_voice_update(audible, !!(frame.flags & FPV_DRONE_WING_AIRBORNE), dt);
            InterlockedExchange(&g_sleigh_audio, sleigh);
            if (have_frame && watching && !(frame.flags & FPV_DRONE_REPLAY)) {
                /* Stop can jump back to a live spot streamed out by playback.
                 * Hold until the script has submitted fresh live probes. */
                fpv_set_paused(1);
                g_wait_for_world = 1;
                g_before_stop = g_bridge.world_seq;
                g_have_world = 0;
                g_base_count = 0;
            }
            if (have_frame && !present_recording(&frame) &&
                !(frame.position[0] == 0.0f && frame.position[1] == 0.0f && frame.position[2] == 0.0f)) {
                /* The first live tick after Stop must not borrow the last
                 * camera step from before Play. */
                if (watching) {
                    g_camera_step.seconds = 0.0f;
                    InterlockedIncrement(&g_bridge.hazard_seq);
                }
                if (frame.impact_count || dot3(frame.angular_velocity, frame.angular_velocity) > 9.0f ||
                    approaching_surface(&frame))
                    InterlockedIncrement(&g_bridge.hazard_seq);
                apply_water(&frame, dt);
                update_riding_grip(&frame);
                tilt_camera(&frame, &frame.camera);
                /* The props are drawn from where the lens sits on the frame, before clear_camera
                 * pushes it out of a surface: that push is along the surface's normal, so on its
                 * back (turtled) it moved the lens down toward the props and the motors came into
                 * view. The frame is rigid, so the props stay where they are in the picture. */
                fpv_camera on_frame = frame.camera;
                /* Only the displayed lens moves. The rigid prop projection, OSD,
                 * radio, collision and vehicle probes keep the live pose. */
                fpv_camera display = on_frame;
                // The sleigh's eye camera is placed by the game thread with
                // the harness. Advancing it here between visual updates would
                // move the lens through the reins at flight speed.
                if (!sleigh) {
                    adjust_display_lens(&display, &frame, tick_us);
                    clear_camera(display.position);
                    write_camera(&display);
                }
                publish_osd(&frame);
                int gpu_signal = analog_publish && send_analog(&frame);
                publish_signal(&frame, gpu_signal);
                publish_props(&frame, &on_frame);
                g_bridge.flags = frame.flags;
                g_bridge.video_noise = (gpu_signal || g_opt[O_SIGNAL_LOSS]) ? 0.0f : frame.video.noise;
                if (g_bridge.pilot_valid && ticks % 25 == 0) {
                    float feet[3];
                    memcpy(feet, g_bridge.pilot, sizeof feet);
                    if (finite3(feet)) fpv_drone_set_pilot_position(g_drone, feet);
                }
                if (ticks % 10000 == 5000) log_wind(&frame);
                memcpy(g_bridge.position, frame.position, sizeof g_bridge.position);
                memcpy(g_bridge.velocity, frame.velocity, sizeof g_bridge.velocity);
                memcpy(g_bridge.rotation, frame.rotation, sizeof g_bridge.rotation);
                g_bridge.cell_voltage = frame.battery.cell_voltage;
                g_bridge.throttle = (frame.flags & FPV_DRONE_CHUPITO) ? frame.motors[0].command :
                                    0.25f * (frame.motors[0].command + frame.motors[1].command +
                                             frame.motors[2].command + frame.motors[3].command);
                for (uint32_t i = 0; i < frame.impact_count && i < FPV_MAX_IMPACTS; i++)
                    if (frame.impacts[i].speed > 3.0f)
                        logf_("impact %.1f m/s object %u surface %.1f m/s", frame.impacts[i].speed, frame.impacts[i].object_id,
                              surface_speed(frame.impacts[i].object_id));
                if (!g_parked) log_riding(&frame); /* frozen: a car leaving under it is not riding */
                g_bridge.speed_kmh = frame.speed_kmh;
                g_bridge.armed = (frame.flags & FPV_DRONE_ARMED) != 0;
                log_switches(&frame);
                if (++ticks % 2500 == 0) {
                    uint32_t moving = 0;
                    for (uint32_t i = 0; i < g_plane_count; i++) moving += g_planes[i].object != 0;
                    logf_("pos (%.1f, %.1f, %.1f) %.0f km/h armed %u, %ld writes, %u world sets, %u planes (%u moving), "
                          "water %d %.1f, disarm reason \"%s\"",
                          frame.position[0], frame.position[1], frame.position[2], frame.speed_kmh, g_bridge.armed,
                          (long)g_bridge.writes, g_world_sets, g_plane_count, moving, g_has_water, g_water,
                          frame.arming_disable_text);
                }
            }
        } else {
            santa_voice_update(0, 0, dt);
            InterlockedExchange(&g_sleigh_audio, 0);
        }

        if (analog_publish && !g_drone) send_analog(NULL);
        LONGLONG end = host_counter();
#ifdef _WIN32
        LONGLONG wait_100ns;
#endif
        if (g_drone && !g_parked) {
            /* Flying: a fixed clock of g_camera_hz, not a fixed wait after the work. */
            LONGLONG period = freq / g_camera_hz;
            next_due += period;
            if (next_due < end - freq / 20) next_due = end + period; /* fell far behind: resync */
#ifdef _WIN32
            LONGLONG left = next_due - end;
            wait_100ns = left > 0 ? left * 10000000 / freq : 0;
#endif
        } else {
            next_due = end;
#ifdef _WIN32
            wait_100ns = 100000; /* 10 ms idle */
#endif
        }
#ifdef _WIN32
        if (wait_100ns > 0) {
            if (timer) {
                LARGE_INTEGER due;
                due.QuadPart = -wait_100ns; /* relative, 100 ns units */
                SetWaitableTimer(timer, &due, 0, NULL, NULL, FALSE);
                WaitForSingleObject(timer, INFINITE);
            } else {
                Sleep((DWORD)((wait_100ns + 9999) / 10000));
            }
        }
#else
        /* Use absolute deadlines so time spent simulating and scheduler
         * jitter do not accumulate. Keep Windows' 10 ms idle cadence. */
        LONGLONG due = (g_drone && !g_parked) ? next_due : end + 10000;
        if (due > end) sleep_until_us(due);
#endif
    }
#ifndef _WIN32
    ui_shutdown();
    if (g_audio_started) pthread_join(g_audio_thread, NULL);
    if (g_drone) despawn();
    if (analog_publish) analog_publish(NULL);
    fpv_global_terminate();
    return NULL;
#endif
}

#ifdef _WIN32
HOST_API FpvBridge *fpvhost_start(const wchar_t *folder) {
    if (g_bridge.magic == BRIDGE_MAGIC) return &g_bridge;
    wchar_t path[MAX_PATH * 2];
    _snwprintf(path, MAX_PATH * 2, L"%ls\\fpvhost.log", folder);
    g_log = _wfopen(path, L"w");
    _snwprintf(g_ini, MAX_PATH * 2, L"%ls\\larpfpv.ini", folder);
    _snwprintf(g_custom_rates, MAX_PATH * 2, L"%ls\\custom_rates.txt", folder);
    /* The folder every libfpv game shares (%APPDATA%\libfpv): the pilot's radio mapping and
     * Betaflight tune come along from the libfpv test app and other libfpv games. */
    /* Allow a test installation to keep its rates and key bindings private. */
    if (setting_int("local_profile", 0) == 1 ||
        fpv_shared_data_dir(g_bridge.data_dir, sizeof g_bridge.data_dir) != FPV_OK) {
        int n = swprintf(path, MAX_PATH * 2, L"%ls\\data", folder);
        if (n < 0 || n >= MAX_PATH * 2 ||
            !WideCharToMultiByte(CP_UTF8, 0, path, -1, g_bridge.data_dir, sizeof g_bridge.data_dir, NULL, NULL)) {
            logf_("cannot resolve local libfpv profile directory");
            return NULL;
        }
    }
    g_bridge.version = BRIDGE_VERSION;
    g_bridge.state = STATE_STARTING;
    set_message("starting");
    g_bridge.magic = BRIDGE_MAGIC;
    logf_("fpvhost " FPVHOST_VERSION ", bridge at %p", (void *)&g_bridge);
    start_analog(folder);
    HANDLE t = CreateThread(NULL, 0, host_thread, NULL, 0, NULL);
    if (!t) {
        logf_("could not start the host thread (%lu)", GetLastError());
        g_bridge.state = STATE_FAILED;
        return &g_bridge;
    }
    SetThreadPriority(t, THREAD_PRIORITY_ABOVE_NORMAL);
    CloseHandle(t);
    if (LIBFPV_MENU) start_ui();
    return &g_bridge;
}
#else
#include "linux/host.h"
#endif
