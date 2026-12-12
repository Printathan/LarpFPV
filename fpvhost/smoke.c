/* Offline check of fpvhost.dll: start it, take off, let it write a fake camera object, let go of
 * the camera and remove the drone. Exits 1 at the first thing that is wrong, 0 if all is well.
 * Run it in a folder with fpvhost.dll and libfpv.dll (it writes fpvhost.log and larpfpv.ini
 * there). Build: gcc -O2 -o smoke.exe fpvhost\smoke.c */
#include <windows.h>
#include <math.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

/* The start of fpvhost.c's FpvBridge, as far as this test uses it (bridge version 12). */
typedef struct {
    uint32_t magic, version;
    volatile LONG request, done;
    uint32_t command;
    float spawn[3], heading, ground;
    volatile int64_t camera;
    volatile LONG writing, state, writes;
    float position[3], speed_kmh;
    uint32_t armed;
    char message[160];
    float velocity[3];
    volatile LONG world_seq;
    float water;
    uint32_t has_water, plane_count;
    volatile uint32_t game_alive;
} Bridge;
_Static_assert(offsetof(Bridge, camera) == 40, "bridge layout");
_Static_assert(offsetof(Bridge, writing) == 48, "bridge layout");
_Static_assert(offsetof(Bridge, message) == 80, "bridge layout");
_Static_assert(offsetof(Bridge, world_seq) == 252, "bridge layout");
_Static_assert(offsetof(Bridge, game_alive) == 268, "bridge layout");

enum { MAGIC = 0x56504C46, VERSION = 12, CMD_SPAWN = 1, CMD_DESPAWN = 2, STATE_READY = 1, STATE_FLYING = 2 };
/* fpvhost.c's camera object offsets (CAM_*), in floats. */
enum { RIGHT = 8, FORWARD = 12, UP = 16, POS = 20, FOV = 28 };

static Bridge *b;
static volatile LONG beating = 1;

#define CHECK(c, ...)                         \
    do {                                      \
        if (!(c)) {                           \
            printf("FAIL: " __VA_ARGS__);     \
            printf("  (host: \"%s\")\n", b ? b->message : ""); \
            return 1;                         \
        }                                     \
    } while (0)

/* The mod's heartbeat (bridge.rs set_game_running): QPC milliseconds, odd, every 20 ms. Without
 * it the host pauses the drone. */
static DWORD WINAPI heartbeat(void *arg) {
    (void)arg;
    LARGE_INTEGER f, c;
    QueryPerformanceFrequency(&f);
    while (beating) {
        QueryPerformanceCounter(&c);
        b->game_alive = (uint32_t)(c.QuadPart * 1000 / f.QuadPart) | 1u;
        Sleep(20);
    }
    b->game_alive = 0;
    return 0;
}

static int request(uint32_t command, int timeout_ms) {
    b->command = command;
    LONG want = InterlockedIncrement(&b->request);
    for (int t = 0; t < timeout_ms && b->done != want; t += 5) Sleep(5);
    return b->done == want;
}

static int finite_n(const float *v, int n) {
    for (int i = 0; i < n; i++)
        if (!isfinite(v[i])) return 0;
    return 1;
}

int main(void) {
    HMODULE m = LoadLibraryExW(L"fpvhost.dll", NULL, LOAD_WITH_ALTERED_SEARCH_PATH);
    if (!m) { printf("FAIL: fpvhost.dll did not load (%lu)\n", GetLastError()); return 1; }
    Bridge *(*start)(const wchar_t *) = (Bridge * (*)(const wchar_t *))(void *)GetProcAddress(m, "fpvhost_start");
    if (!start) { printf("FAIL: fpvhost.dll has no fpvhost_start\n"); return 1; }
    wchar_t dir[MAX_PATH];
    GetCurrentDirectoryW(MAX_PATH, dir);
    b = start(dir);
    CHECK(b && b->magic == MAGIC && b->version == VERSION, "bridge magic %#x version %u, want %#x version %u\n",
          b ? b->magic : 0, b ? b->version : 0, MAGIC, VERSION);
    for (int i = 0; i < 1500 && b->state == 0; i++) Sleep(20);
    CHECK(b->state == STATE_READY, "state %ld after start, want %d (ready)\n", b->state, STATE_READY);
    printf("ready: %s\n", b->message);

    HANDLE beat = CreateThread(NULL, 0, heartbeat, NULL, 0, NULL);
    CHECK(beat != NULL, "could not start the heartbeat thread\n");

    /* A fake camera object: its first 8 bytes stand for the vtable fpvhost checks. */
    static _Alignas(16) float cam[64];
    const uintptr_t vtable = 0x1234;
    memcpy(cam, &vtable, sizeof vtable);
    b->spawn[0] = 100.0f; b->spawn[1] = 200.0f; b->spawn[2] = 30.0f;
    b->heading = 0.5f; b->ground = 30.0f;
    CHECK(request(CMD_SPAWN, 5000), "the take-off was not handled within 5 s\n");
    CHECK(b->state == STATE_FLYING, "state %ld after take-off, want %d (flying)\n", b->state, STATE_FLYING);
    b->camera = (int64_t)(uintptr_t)cam;

    Sleep(1000);
    LONG w1 = b->writes;
    Sleep(2000);
    LONG w2 = b->writes;
    printf("writes: %ld after 1 s, %ld after 3 s\n", w1, w2);
    CHECK(w1 > 0, "no camera writes in the first second\n");
    CHECK(w2 - w1 >= 1000, "%ld camera writes in 2 s, want at least 1000 (camera_hz 1000 writes 2000)\n", w2 - w1);

    float *pos = cam + POS;
    int16_t sector[2];
    memcpy(sector, &cam[POS + 3], 4);
    float x = pos[0] + sector[0] * 32.0f, y = pos[1] + sector[1] * 32.0f, z = pos[2];
    printf("pose: (%.2f %.2f %.2f) fov %.1f, host at (%.2f %.2f %.2f)\n", x, y, z, cam[FOV], b->position[0],
           b->position[1], b->position[2]);
    CHECK(finite_n(cam + RIGHT, 3) && finite_n(cam + FORWARD, 3) && finite_n(cam + UP, 3) && finite_n(pos, 3),
          "the camera rows or position are not finite\n");
    CHECK(fabsf(x - 100.0f) < 10.0f && fabsf(y - 200.0f) < 10.0f && fabsf(z - 30.0f) < 10.0f,
          "the camera is at (%.2f %.2f %.2f), not near the take-off point (100 200 30)\n", x, y, z);
    CHECK(cam[FOV] >= 20.0f && cam[FOV] <= 150.0f, "field of view %.1f, want 20 to 150\n", cam[FOV]);
    float fwd = sqrtf(cam[FORWARD] * cam[FORWARD] + cam[FORWARD + 1] * cam[FORWARD + 1] + cam[FORWARD + 2] * cam[FORWARD + 2]);
    CHECK(fabsf(fwd - 1.0f) < 0.01f, "the forward row has length %.3f, want 1\n", fwd);

    /* Let go of the camera the way the mod does (bridge.rs detach_camera): no write after. */
    b->camera = 0;
    MemoryBarrier();
    for (int i = 0; i < 1000 && b->writing; i++) Sleep(1);
    CHECK(!b->writing, "the host stayed inside a camera write for 1 s\n");
    LONG w3 = b->writes;
    float before[64];
    memcpy(before, cam, sizeof before);
    Sleep(200);
    CHECK(b->writes == w3 && memcmp(before, cam, sizeof before) == 0, "the camera was written after it was let go\n");

    CHECK(request(CMD_DESPAWN, 5000), "the removal was not handled within 5 s\n");
    CHECK(b->state == STATE_READY, "state %ld after removal, want %d (ready)\n", b->state, STATE_READY);
    beating = 0;
    WaitForSingleObject(beat, 1000);
    printf("PASS\n");
    return 0;
}
