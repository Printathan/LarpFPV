/* Recorded harness bells and four pre-rendered calls. All timings are
 * controlled by the flight clock. Only the audio thread owns playback. */
#pragma once
#ifdef _WIN32
#include <windows.h>
#else
#include "linux/platform.h"
#endif
#include <math.h>
#include <stdint.h>
#include <string.h>

enum { SANTA_CALLS = 4, SANTA_SILENT = 0, SANTA_BELLS = 1, SANTA_FIRST = 2 };
static volatile LONG santa_request;
typedef struct { const int16_t *pcm; unsigned frames; } SantaClip;
enum { BELL_SET = 8, BELL_LENGTH = 14400, SANTA_CLIPS = SANTA_CALLS+1 };
static SantaClip santa_clips[SANTA_CLIPS];

/* Resolve the resources once, before starting the audio loop. These are
 * canonical mono RIFF files from tools/santa. No file I/O during flight. */
#ifdef _WIN32
extern IMAGE_DOS_HEADER __ImageBase;
#else
/* Keep the clips in the Linux host just like the Windows resources.
 * The assembler reads the originals at build time from the source tree. */
#define SANTA_WAV(name) \
    __asm__(".pushsection .rodata.santa,\"a\",@progbits\n.balign 4\n" \
            "santa_" #name "_start:\n.incbin \"fpvhost/santa/" #name ".wav\"\n" \
            "santa_" #name "_end:\n.popsection\n"); \
    extern const uint8_t santa_##name##_start[], santa_##name##_end[]
SANTA_WAV(laugh);
SANTA_WAV(dasher);
SANTA_WAV(presents);
SANTA_WAV(stars);
SANTA_WAV(bells);
#undef SANTA_WAV
#endif

static LONG santa_read(volatile LONG *value) {
#ifdef _WIN32
    return InterlockedCompareExchange(value, 0, 0);
#else
    return __atomic_load_n(value, __ATOMIC_ACQUIRE);
#endif
}

static int santa_voice_load(void) {
#ifdef _WIN32
    HMODULE mod = (HMODULE)&__ImageBase;
#else
#define SANTA_RANGE(name) {santa_##name##_start, santa_##name##_end}
    static const struct { const uint8_t *start, *end; } wav[SANTA_CLIPS] = {
        SANTA_RANGE(laugh), SANTA_RANGE(dasher), SANTA_RANGE(presents),
        SANTA_RANGE(stars), SANTA_RANGE(bells)
    };
#undef SANTA_RANGE
#endif
    int loaded = 0;
    for (int i = 0; i < SANTA_CLIPS; ++i) {
#ifdef _WIN32
        HRSRC r = FindResourceW(mod, MAKEINTRESOURCEW(201+i), MAKEINTRESOURCEW(10));
        if (!r) continue;
        DWORD size = SizeofResource(mod, r);
        HGLOBAL data = LoadResource(mod, r);
        const uint8_t *p = data ? (const uint8_t *)LockResource(data) : NULL;
#else
        const uint8_t *p = wav[i].start;
        size_t size = (uintptr_t)wav[i].end - (uintptr_t)p;
#endif
        const int bells = i == SANTA_CALLS;
        uint32_t rate = bells ? 48000 : 24000;
        if (!p || size < 48 || (size & 1)) continue;
        if (bells ? size != 44 + 2*BELL_SET*BELL_LENGTH*sizeof(int16_t) : size > 44 + 6*48000) continue;
        uint32_t header[11];
        memcpy(header, p, sizeof header);
        if (memcmp(p,"RIFF",4) || memcmp(p+8,"WAVEfmt ",8) || header[4] != 16 ||
            header[5] != 0x00010001 || header[6] != rate || header[7] != 2*rate || header[8] != 0x00100002 ||
            memcmp(p+36,"data",4) || header[10] != size-44) continue;
        santa_clips[i] = (SantaClip){(const int16_t *)(p+44), (size-44)/2};
        ++loaded;
    }
    return loaded;
}

static float santa_random(uint32_t *state) {
    uint32_t x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    return (x >> 8) * (1.f / 16777216.f);
}

/* One atomic command also keeps the bells going between phrases. Expire
 * unheard calls instead of building a queue while the output is unavailable. */
static void santa_voice_update(int enabled, int flying, float dt) {
    static uint32_t seed = 0x67c51227u;
    static unsigned next;
    static float wait, valid;
    if (!enabled || !flying) {
        if (wait > 0) InterlockedExchange(&santa_request, SANTA_SILENT);
        wait = valid = 0;
        return;
    }
    if (!(dt > 0 && dt < 1.f)) return;
    if (wait == 0) {
        InterlockedExchange(&santa_request, SANTA_BELLS);
        wait = 8.f + 4.f*santa_random(&seed);
    }
    if (valid > 0 && (valid -= dt) <= 0)
        InterlockedExchange(&santa_request, SANTA_BELLS);
    wait -= dt;
    if (wait <= 0) {
        InterlockedExchange(&santa_request, SANTA_FIRST + next);
        next = (next+1) % SANTA_CALLS;
        valid = 6.f;
        wait = 35.f + 25.f*santa_random(&seed);
    }
}

/* Two independent sets of clappers, each with eight natural variations.
 * Alternate pairs of voices let the last shake ring out over the next. */
typedef struct {
    const int16_t *pcm;
    float offset, step, left, right;
} SantaBell;
typedef struct {
    SantaBell bells[4];
    uint32_t seed;
    unsigned cursor, beat, swing, pulse, last[2];
    float accent, duck;
    LONG command;
} SantaMix;

static uint32_t santa_bell_seed;

static void santa_shake(SantaMix *mix) {
    uint32_t *seed = &mix->seed;
    unsigned side = mix->pulse++ & 1;
    // Land a strong and a lighter shake in each 1.8 Hz stride.
    if (!side) {
        mix->swing = 12600 + (unsigned)(2320*santa_random(seed));
        mix->accent = .87f + .22f*santa_random(seed);
    }
    mix->beat = side ? 26667 - mix->swing : mix->swing;
    const int16_t *bank = santa_clips[SANTA_CALLS].pcm;
    if (!bank) return;
    float power = mix->accent * (side ? .57f+.36f*santa_random(seed) : 1.f);
    for (unsigned i=0; i<2; ++i) {
        SantaBell *b = &mix->bells[2*side+i];
        unsigned take = (mix->last[i] + 1 + (unsigned)((BELL_SET-1)*santa_random(seed))) % BELL_SET;
        mix->last[i] = take;
        b->pcm = bank + (i*BELL_SET+take)*BELL_LENGTH;
        b->step = (i ? .89f : .70f) + .135f*santa_random(seed);
        b->offset = i ? -(1590.f + 2070.f*santa_random(seed))*b->step : 0;
        float gain = power*(i ? .124f : .156f)*(.79f+.38f*santa_random(seed))/32768.f;
        float pan = (i ? .24f : -.24f)+.29f*(santa_random(seed)-.5f);
        b->left = gain*(1.f-pan);
        b->right = gain*(1.f+pan);
    }
}

static void santa_voice_mix(float *stereo, int frames) {
    static SantaMix mix;
    LONG cmd = santa_read(&santa_request);
    if (!cmd) {
        if (mix.command) memset(&mix, 0, sizeof mix);
        return;
    }
    if (!mix.command) {
        if (!santa_bell_seed) {
#ifdef _WIN32
            LARGE_INTEGER stamp;
            QueryPerformanceCounter(&stamp);
            santa_bell_seed = stamp.LowPart | 1u;
#else
            santa_bell_seed = (uint32_t)monotonic_us() | 1u;
#endif
        }
        santa_random(&santa_bell_seed);
        mix.seed = santa_bell_seed;
    }
    if (mix.command != cmd) mix.cursor = 0;
    mix.command = cmd;
    const SantaClip *clip = cmd >= SANTA_FIRST && cmd < SANTA_FIRST + SANTA_CALLS
        ? &santa_clips[cmd-SANTA_FIRST] : NULL;
    for (int i=0; i<frames; ++i) {
        float voice = 0;
        int talking = clip && mix.cursor < clip->frames*2;
        if (talking) {
            unsigned k = mix.cursor >> 1;
            voice = clip->pcm[k];
            if ((mix.cursor & 1) && k+1 < clip->frames) voice = .5f*(voice+clip->pcm[k+1]);
            ++mix.cursor;
            voice *= .44f/32768.f;
        }
        mix.duck += ((float)talking-mix.duck)*(talking ? .0012f : .00012f);
        if (!mix.beat) santa_shake(&mix);
        --mix.beat;
        float l = 0, r = 0;
        for (int n=0; n<4; ++n) {
            SantaBell *b = &mix.bells[n];
            if (!b->pcm || b->offset >= BELL_LENGTH-1) continue;
            float t = b->offset;
            b->offset += b->step;
            if (t < 0) continue;
            unsigned k = (unsigned)t;
            float ring = b->pcm[k] + (t-k)*(b->pcm[k+1]-b->pcm[k]);
            l += ring*b->left;
            r += ring*b->right;
        }
        float level = .90f-.52f*mix.duck;
        stereo[2*i] = voice+l*level;
        stereo[2*i+1] = voice+r*level;
    }
}
