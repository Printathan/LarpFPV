/* Offline check of fpvhost.dll: verifies CLI rate sanitization and overlay_key parsing, starts
 * the host with overlay_key + custom_rates.txt, takes off, lets it write a fake camera object,
 * lets go of the camera and removes the drone. Exits 1 at the first thing that is wrong, 0 if all
 * is well. Run next to fpvhost.dll and libfpv.dll. Data goes in a new test folder.
 * Build: gcc -O2 -o smoke.exe fpvhost\smoke.c */
#include <windows.h>
#include <math.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#define MAX_PLANES 48
#define MAX_OPTIONS 20

typedef struct {
    float point[3], normal[3], radius;
    uint32_t object;
    float origin[3], velocity[3], rotation[4], angular[3];
} WorldPlane;

/* The start of fpvhost.c's FpvBridge, plus the profile at the end (bridge version 14). */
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
    uint64_t world_us;
    WorldPlane planes[MAX_PLANES];
    float cell_voltage, throttle;
    volatile LONG opt_request, opt_done;
    int32_t opt_index, opt_delta;
    volatile LONG menu_seq;
    uint32_t opt_count;
    int32_t opt_values[MAX_OPTIONS];
    char opt_labels[MAX_OPTIONS][24];
    char opt_texts[MAX_OPTIONS][40];
    uint8_t unused[8080 - 4904 - MAX_OPTIONS * 40];
    char data_dir[MAX_PATH * 3];
} Bridge;
_Static_assert(sizeof(WorldPlane) == 84, "bridge layout");
_Static_assert(offsetof(Bridge, camera) == 40, "bridge layout");
_Static_assert(offsetof(Bridge, writing) == 48, "bridge layout");
_Static_assert(offsetof(Bridge, message) == 80, "bridge layout");
_Static_assert(offsetof(Bridge, world_seq) == 252, "bridge layout");
_Static_assert(offsetof(Bridge, game_alive) == 268, "bridge layout");
_Static_assert(offsetof(Bridge, world_us) == 272, "bridge layout");
_Static_assert(offsetof(Bridge, planes) == 280, "bridge layout");
_Static_assert(offsetof(Bridge, opt_request) == 4320, "bridge layout");
_Static_assert(offsetof(Bridge, opt_values) == 4344, "bridge layout");
_Static_assert(offsetof(Bridge, opt_labels) == 4424, "bridge layout");
_Static_assert(offsetof(Bridge, opt_texts) == 4904, "bridge layout");
_Static_assert(offsetof(Bridge, data_dir) == 8080, "bridge layout");

enum {
    MAGIC = 0x56504C46, VERSION = 14,
    CMD_SPAWN = 1, CMD_DESPAWN = 2,
    STATE_READY = 1, STATE_FLYING = 2,
    O_RATES_INDEX = 6, O_NPC_REACTIONS_INDEX = 19
};
/* fpvhost.c's camera object offsets (CAM_*), in floats. */
enum { RIGHT = 8, FORWARD = 12, UP = 16, POS = 20, FOV = 28 };

static Bridge *b;
static volatile LONG beating = 1;
static int g_checks_passed;

#define CHECK(c, ...)                         \
    do {                                      \
        if (!(c)) {                           \
            printf("FAIL: " __VA_ARGS__);     \
            printf("  (host: \"%s\")\n", b ? b->message : ""); \
            return 1;                         \
        }                                     \
        g_checks_passed++;                    \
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

static int opt_step(int32_t index, int32_t delta, int timeout_ms) {
    b->opt_index = index;
    b->opt_delta = delta;
    MemoryBarrier();
    LONG want = InterlockedIncrement(&b->opt_request);
    for (int t = 0; t < timeout_ms && b->opt_done != want; t += 5) Sleep(5);
    return b->opt_done == want;
}

static int finite_n(const float *v, int n) {
    for (int i = 0; i < n; i++)
        if (!isfinite(v[i])) return 0;
    return 1;
}

static int read_file_text(const wchar_t *path, char *out, size_t out_size) {
    FILE *f = _wfopen(path, L"rb");
    if (!f) {
        out[0] = 0;
        return 0;
    }
    size_t n = fread(out, 1, out_size - 1, f);
    fclose(f);
    out[n] = 0;
    return 1;
}

typedef int (*SanitizeRatesFn)(const char *, char *, size_t);
typedef int (*ParseOverlayKeyFn)(const char *);

static int test_helpers(HMODULE m) {
    SanitizeRatesFn sanitize = (SanitizeRatesFn)(void *)GetProcAddress(m, "fpvhost_sanitize_rates");
    ParseOverlayKeyFn parse_key = (ParseOverlayKeyFn)(void *)GetProcAddress(m, "fpvhost_parse_overlay_key");
    CHECK(sanitize != NULL, "fpvhost.dll has no fpvhost_sanitize_rates\n");
    CHECK(parse_key != NULL, "fpvhost.dll has no fpvhost_parse_overlay_key\n");

    char out[2048];
    const char *full_diff =
        "# Betaflight / STM32F405 (S405) 4.5.1\r\n"
        "board_name MATEKF405\r\n"
        "set motor_pwm_protocol = DSHOT600\r\n"
        "# rateprofile 0\r\n"
        "rateprofile 0 # profile comment\r\n"
        "  set rates_type = actual  \r\n"
        "set roll_rc_rate = 18\r\n"
        "set pitch_rc_rate = 19\r\n"
        "set yaw_rc_rate = 17\r\n"
        "set roll_srate = 72\r\n"
        "set pitch_srate = 73\r\n"
        "set yaw_srate = 65\r\n"
        "set roll_expo = 55\r\n"
        "set pitch_expo = 54\r\n"
        "set yaw_expo = 45\r\n"
        "set roll_rate_limit = 1998\r\n"
        "set pitch_rate_limit = 1998\r\n"
        "set yaw_rate_limit = 1998\r\n"
        "set thr_mid = 50\r\n"
        "set thr_expo = 20\r\n"
        "save\r\n";
    const char *expected_full =
        "rateprofile 0\n"
        "set rates_type = ACTUAL\n"
        "set roll_rc_rate = 18\n"
        "set pitch_rc_rate = 19\n"
        "set yaw_rc_rate = 17\n"
        "set roll_srate = 72\n"
        "set pitch_srate = 73\n"
        "set yaw_srate = 65\n"
        "set roll_expo = 55\n"
        "set pitch_expo = 54\n"
        "set yaw_expo = 45\n"
        "set roll_rate_limit = 1998\n"
        "set pitch_rate_limit = 1998\n"
        "set yaw_rate_limit = 1998\n"
        "set thr_mid = 50\n"
        "set thr_expo = 20";
    int n = sanitize(full_diff, out, sizeof out);
    CHECK(n == 16 && strcmp(out, expected_full) == 0, "sanitize full diff got %d lines:\n%s\n", n, out);

    n = sanitize("\xEF\xBB\xBFset roll_rc_rate=22\n\tset thr_expo=35 # trailing\n", out, sizeof out);
    CHECK(n == 2 && strcmp(out, "set roll_rc_rate = 22\nset thr_expo = 35") == 0,
          "sanitize compact lines got %d: \"%s\"\n", n, out);

    CHECK(sanitize("", out, sizeof out) == 0 && out[0] == 0, "empty rate input should fail\n");
    CHECK(sanitize("   # only a comment\r\n\t\n", out, sizeof out) == 0, "comment-only rate input should fail\n");
    CHECK(sanitize("defaults\nbl\nsave\nset gyro_lpf1_static_hz = 250\n", out, sizeof out) == 0,
          "non-rate CLI lines should be rejected\n");
    CHECK(sanitize("set roll_rc_rate_extra = 18\nrateprofile_bad 0\n", out, sizeof out) == 0,
          "prefix collisions should be rejected\n");
    CHECK(sanitize("set roll_rc_rate = abc\n", out, sizeof out) == 0, "non-numeric rc_rate should fail\n");
    CHECK(sanitize("set roll_rc_rate =\n", out, sizeof out) == 0, "missing rate value should fail\n");
    CHECK(sanitize("set roll_rc_rate = 5000\n", out, sizeof out) == 0, "out-of-range rate value should fail\n");
    CHECK(sanitize("set roll_rc_rate = 0\n", out, sizeof out) == 0, "RC rate starts at 1\n");
    CHECK(sanitize("set yaw_srate = 256\n", out, sizeof out) == 0, "srate ends at 255\n");
    CHECK(sanitize("set thr_mid = 101", out, sizeof out) == 0, "midpoint ends at 100\n");
    CHECK(sanitize("set thr_expo = 101", out, sizeof out) == 0, "throttle expo ends at 100\n");
    CHECK(sanitize("set roll_expo = 17\nset yaw_expo = 500", out, sizeof out) == 0 && !out[0],
          "invalid expo must reject the whole batch\n");
    CHECK(!sanitize("set pitch_rate_limit = 199", out, sizeof out) &&
          !sanitize("set yaw_rate_limit = 1999", out, sizeof out), "rate limit must be 200-1998\n");
    CHECK(sanitize("rateprofile 3\nset yaw_rate_limit = 200\nset yaw_expo = 100\nset pitch_rc_rate = 255",
                   out, sizeof out) == 4, "valid rate boundaries\n");
    CHECK(!sanitize("rateprofile 4", out, sizeof out) && !sanitize("rateprofile 5", out, sizeof out),
          "this firmware supports profiles 0 through 3\n");
    CHECK(sanitize("set rates_type = BOGUS\n", out, sizeof out) == 0, "unknown rates_type should fail\n");
    CHECK(sanitize("rateprofile 9\n", out, sizeof out) == 0, "out-of-range rateprofile should fail\n");
    CHECK(sanitize("rateprofile \n", out, sizeof out) == 0, "empty rateprofile should fail\n");
    CHECK(sanitize("set roll_rc_rate = 18\x80\n", out, sizeof out) == 0, "non-ASCII rate line should fail\n");

    /* Exact FPV_KEY_* values from libfpv.h: PageUp=260, PageDown=261, Insert=264, Delete=265, F1=273..F12=284 */
    CHECK(parse_key("F1") == 273, "F1 key code mismatch\n");
    CHECK(parse_key("F4") == 276, "F4 key code mismatch\n");
    CHECK(parse_key("F11") == 283, "F11 key code mismatch\n");
    CHECK(parse_key("  f12 \r\n") == 284, "f12 key code mismatch\n");
    CHECK(parse_key("Insert") == 264 && parse_key("insert") == 264, "Insert key code mismatch\n");
    CHECK(parse_key("Delete") == 265, "Delete key code mismatch\n");
    CHECK(parse_key("PageUp") == 260, "PageUp key code mismatch\n");
    CHECK(parse_key("PageDown") == 261, "PageDown key code mismatch\n");
    CHECK(parse_key("283") == 283 && parse_key("264") == 264, "integer overlay_key code mismatch\n");
    CHECK(!parse_key("F2") && !parse_key("F3") && !parse_key("274") && !parse_key("275"),
          "reserve flight keys by name and number\n");
    CHECK(!parse_key("F5") && !parse_key("F10") && !parse_key("277") && !parse_key("282"),
          "reserve game function keys\n");
    CHECK(!parse_key("267") && !parse_key("272"), "unsupported modifiers must not hide settings\n");
    CHECK(parse_key("") == 0 && parse_key("   ") == 0, "empty overlay_key should return 0\n");
    CHECK(parse_key("0") == 0 && parse_key("-1") == 0 && parse_key("27") == 0, "disallowed integer keys should return 0\n");
    CHECK(parse_key("F0") == 0 && parse_key("F13") == 0 && parse_key("9999") == 0 &&
          parse_key("BogusKey") == 0 && parse_key("283xyz") == 0,
          "invalid overlay_key names should return 0\n");
    return 0;
}

int main(void) {
    wchar_t cwd[MAX_PATH], dir[MAX_PATH], data_dir[MAX_PATH * 2];
    DWORD n = GetCurrentDirectoryW(MAX_PATH, cwd);
    CHECK(n && n < MAX_PATH - 70, "working directory too long\n");
    _snwprintf(dir, MAX_PATH, L"%ls\\smoke-%lu-%llu", cwd, GetCurrentProcessId(), GetTickCount64());
    _snwprintf(data_dir, MAX_PATH * 2, L"%ls\\data", dir);
    CHECK(CreateDirectoryW(dir, NULL) && CreateDirectoryW(data_dir, NULL), "create test profile\n");
    /* A second private folder catches an unintended fallback to the shared path. */
    SetEnvironmentVariableW(L"LIBFPV_DATA_DIR", dir);

    /* Seed larpfpv.ini (overlay_key=F11, rates=4) and custom_rates.txt before starting fpvhost. */
    wchar_t ini_path[MAX_PATH * 2], rates_path[MAX_PATH * 2], settings_json[MAX_PATH * 2], log_path[MAX_PATH * 2];
    _snwprintf(ini_path, MAX_PATH * 2, L"%ls\\larpfpv.ini", dir);
    _snwprintf(rates_path, MAX_PATH * 2, L"%ls\\custom_rates.txt", dir);
    _snwprintf(settings_json, MAX_PATH * 2, L"%ls\\settings.json", data_dir);
    _snwprintf(log_path, MAX_PATH * 2, L"%ls\\fpvhost.log", dir);

    CHECK(WritePrivateProfileStringW(L"settings", L"local_profile", L"1", ini_path), "local profile\n");
    /* Regression: the old override truncated a valid profile at 65,535 bytes. */
    FILE *json = _wfopen(settings_json, L"wb");
    CHECK(json, "create large profile\n");
    fputs("{\"overlayToggleKey\":276,\"hintsSeen\":[\"", json);
    for (int k = 0; k < 70000; k++) fputc('x', json);
    fputs("end-of-large-hint\"],\"cameraFov\":113}", json);
    CHECK(!fclose(json), "write large profile\n");
    WritePrivateProfileStringW(L"settings", L"overlay_key", L"F11", ini_path);
    WritePrivateProfileStringW(L"settings", L"rates", L"4", ini_path);
    FILE *rf = _wfopen(rates_path, L"wb");
    if (!rf) { printf("FAIL: could not write custom_rates.txt\n"); return 1; }
    fputs("set rates_type = ACTUAL\nset roll_rc_rate = 18\nset pitch_rc_rate = 18\nset yaw_rc_rate = 18\n", rf);
    fclose(rf);

    HMODULE m = LoadLibraryExW(L"fpvhost.dll", NULL, LOAD_WITH_ALTERED_SEARCH_PATH);
    if (!m) { printf("FAIL: fpvhost.dll did not load (%lu)\n", GetLastError()); return 1; }
    if (test_helpers(m) != 0) return 1;

    Bridge *(*start)(const wchar_t *) = (Bridge * (*)(const wchar_t *))(void *)GetProcAddress(m, "fpvhost_start");
    if (!start) { printf("FAIL: fpvhost.dll has no fpvhost_start\n"); return 1; }
    b = start(dir);
    CHECK(b && b->magic == MAGIC && b->version == VERSION, "bridge magic %#x version %u, want %#x version %u\n",
          b ? b->magic : 0, b ? b->version : 0, MAGIC, VERSION);
    /* Whoop models and guard probes must read the private preset even when the
     * shared profile points at a five-inch quad. This path is available immediately. */
    char profile[MAX_PATH * 3];
    CHECK(WideCharToMultiByte(CP_UTF8, 0, data_dir, -1, profile, sizeof profile, NULL, NULL) &&
          strncmp(b->data_dir, profile, sizeof profile) == 0, "wrong bridge profile for local_profile=1\n");
    for (int i = 0; i < 1500 && b->state == 0; i++) Sleep(20);
    CHECK(b->state == STATE_READY, "state %ld after start, want %d (ready)\n", b->state, STATE_READY);
    printf("ready: %s\n", b->message);
    CHECK(b->opt_count > O_NPC_REACTIONS_INDEX &&
          strcmp(b->opt_labels[O_NPC_REACTIONS_INDEX], "NPC reactions") == 0 &&
          b->opt_values[O_NPC_REACTIONS_INDEX] == 1 &&
          strcmp(b->opt_texts[O_NPC_REACTIONS_INDEX], "On") == 0,
          "NPC reactions did not start On in a fresh profile\n");

    /* The host applies overlay_key=F11 through libfpv after initialization. */
    static char json_buf[131072];
    CHECK(read_file_text(settings_json, json_buf, sizeof json_buf), "could not read %ls\n", settings_json);
    CHECK(strstr(json_buf, "end-of-large-hint") && strstr(json_buf, "\"cameraFov\": 113"),
          "large profile lost unrelated settings\n");
    const char *otk = strstr(json_buf, "\"overlayToggleKey\"");
    const char *colon = otk ? strchr(otk, ':') : NULL;
    CHECK(colon && atoi(colon + 1) == 283, "settings.json overlayToggleKey was not set to 283 (F11): %s\n", json_buf);

    /* Step O_RATES from 4 (Racing) -> 5 (Custom (CLI)); after 1.2 s debounce it applies custom_rates.txt. */
    CHECK(opt_step(O_RATES_INDEX, 1, 1000), "O_RATES step was not handled within 1 s\n");
    CHECK(b->opt_values[O_RATES_INDEX] == 5 && strcmp(b->opt_texts[O_RATES_INDEX], "Custom (CLI)") == 0,
          "O_RATES value %d text \"%s\", want 5 \"Custom (CLI)\"\n",
          b->opt_values[O_RATES_INDEX], b->opt_texts[O_RATES_INDEX]);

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
    for (int on = 0; on <= 1; ++on) {
        CHECK(opt_step(O_NPC_REACTIONS_INDEX, 1, 1000), "NPC reactions did not switch\n");
        CHECK(b->state == STATE_FLYING && b->opt_values[O_NPC_REACTIONS_INDEX] == on &&
              !strcmp(b->opt_texts[O_NPC_REACTIONS_INDEX], on ? "On" : "Off"),
              "NPC reactions did not update in flight (want %d)\n", on);
        CHECK(GetPrivateProfileIntW(L"settings", L"npc_reactions", 9, ini_path) == (UINT)on,
              "NPC reactions did not save %d\n", on);
    }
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

    static char log_buf[65536];
    CHECK(read_file_text(log_path, log_buf, sizeof log_buf), "could not read fpvhost.log\n");
    CHECK(strstr(log_buf, "settings window: libfpv's own (F11)") != NULL,
          "fpvhost.log did not log active settings key (F11)\n");
    CHECK(strstr(log_buf, "custom rates: applied 4 line(s) from custom_rates.txt") != NULL,
          "fpvhost.log did not log custom_rates.txt application\n");

    printf("PASS (%d checks)\n", g_checks_passed);
    return 0;
}
