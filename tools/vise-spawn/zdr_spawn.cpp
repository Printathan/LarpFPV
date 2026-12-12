// zdr-spawn.asi: VISE native plugin (C ABI 1.1, SDK v0.3.2) that proves a prop model loads and shows it, and runs
// small scripted tests with it. zdr-spawn.txt beside the plugin is a script run top to bottom once the player is in
// the world (grammar at read_config). Model lines ("name [right forward up]") are spawned as before: per model its
// 64-bit key, IS_MODEL_VALID and IS_MODEL_IN_CDIMAGE are logged, it is requested (20 s timeout) and created via
// CREATE_OBJECT_NO_OFFSET with the script program's object task token (the path vise-menu's object spawner and
// vise-skate use on 1.0.2.1), side by side 1.5 m in front of the player (or at an `at` anchor), 1.5 m apart.
// Directives: at, tp, freeze, spin, follow, cam, collide, wait, shot, where. Every line is "[seconds] ZDRSPAWN ...";
// per-item lines are "ZDRSPAWN [i name] ..." and "ZDRSPAWN [step i line n] ...", and one failing item does not stop
// the others. The last line is "ZDRSPAWN done created=N/N" or "ZDRSPAWN FAIL <why>" (also when only some items
// worked). `shot <tag>` logs "ZDRSPAWN SHOT <tag>" and holds the scene 2 s for a screenshot.
// Task-token, task pin and memory-guard code: reduced from vise-skate src/board.cpp (itself reduced from vise-menu
// scarlett_runtime.cpp), both MIT: notices in LICENSE.third-party. The rest is GPL-3.0 like this repository.
#include <windows.h>
#include <psapi.h>

#include <vise.hpp>

#include <algorithm>
#include <cmath>
#include <cstdarg>
#include <cstdio>
#include <cstring>
#include <string_view>

namespace {

// ---- natives (GTA VI 1.0.2.1; hashes as vise-skate board.cpp / vise-menu natives.hpp) ----------------------------
constexpr uint64_t PLAYER_PED_ID = 0x6471F11FF69D8A77ull;
constexpr uint64_t DOES_ENTITY_EXIST = 0xD1F0E9882BD42914ull;
constexpr uint64_t IS_ENTITY_DEAD = 0x18AFB44582A4E077ull;
constexpr uint64_t IS_SCREEN_FADED_OUT = 0x20D007B80AB8D37Full;
constexpr uint64_t IS_PLAYER_SWITCH_IN_PROGRESS = 0xAD6886E212DF34E0ull;
constexpr uint64_t GET_ENTITY_COORDS = 0x6C660BB25792A0F9ull;   // h, b -> v3
constexpr uint64_t GET_ENTITY_HEADING = 0x91D0AAF83DCF226Aull;  // h -> f32 radians
constexpr uint64_t SET_ENTITY_HEADING = 0xBA3B9AE430D463F9ull;  // h, f32 radians
constexpr uint64_t IS_MODEL_VALID = 0xF848F103C6D37271ull;
constexpr uint64_t IS_MODEL_IN_CDIMAGE = 0x8E930071290C4928ull;
constexpr uint64_t REQUEST_MODEL = 0x9DB903CF05D701C5ull;
constexpr uint64_t HAS_MODEL_LOADED = 0x622A2E49ED7C4747ull;
constexpr uint64_t SET_MODEL_AS_NO_LONGER_NEEDED = 0xD742B065B5269106ull;
// 11 cells {model, v3 (2), 0 net, 1 host, 0 unread, dynamic, force_object, flags, 0, object task token} -> task pointer.
// Both vise-skate and vise-menu (v0.3.2 scarlett_runtime.cpp submit_object_create_task) call this hash.
constexpr uint64_t CREATE_OBJECT_NO_OFFSET = 0xB5D931480F975EE7ull;
constexpr uint64_t SET_ENTITY_AS_MISSION_ENTITY = 0xF7D1A79123E63D77ull;  // h, b, b
constexpr uint64_t FREEZE_ENTITY_POSITION = 0x294E68AB82610485ull;        // h, b
// Script modes. Hashes and cell counts: rage.tools natives.json (research.arg_cells), VISE 0.3.2 profile, vise-menu
// trainer.cpp calls. Handles 2 cells, vectors 2 cells, camera handles 1 cell; rotations and headings in radians.
constexpr uint64_t SET_ENTITY_COORDS_NO_OFFSET = 0x53E25C7ADC65CCAEull;  // h, v3, b, b, b, f32
constexpr uint64_t SET_ENTITY_ROTATION = 0x0121BBE16337CEB2ull;          // h, v3, i32 order, b
constexpr uint64_t SET_ENTITY_COLLISION = 0xF6BAC47309907DF6ull;         // h, b, b, b
constexpr uint64_t GET_OFFSET_FROM_ENTITY_IN_WORLD_COORDS = 0x4F1ED7B7E7660CD7ull;  // h, v3 -> v3
constexpr uint64_t HAS_COLLISION_LOADED_AROUND_ENTITY = 0xAD4630A3414E9FF6ull;      // h -> b
constexpr uint64_t HAS_COLLISION_LOADED_AROUND_POSITION = 0xEC63BA54940423B9ull;    // v3 -> b
constexpr uint64_t REQUEST_COLLISION_AT_COORD = 0x9D5FCC36F5C8DF0Eull;              // v3
constexpr uint64_t LOAD_SCENE_START_SPHERE = 0x40D0E830AEC0755Aull;                 // v3, f32, i32 -> b
constexpr uint64_t IS_LOAD_SCENE_LOADED = 0xA3F8F868F6F608E4ull;
constexpr uint64_t LOAD_SCENE_STOP = 0x63C1863CA574FEE6ull;  // not NEW_LOAD_SCENE_STOP (vise-menu natives.hpp)
constexpr uint64_t GET_FRAME_COUNT = 0x030EFF3E882056A7ull;
constexpr uint64_t GET_GAMEPLAY_CAM_COORD = 0xF467A691A6ACDFDFull;
constexpr uint64_t GET_GAMEPLAY_CAM_ROT = 0xA7D6A859FDAD2D4Aull;  // i32 order -> v3
constexpr uint64_t GET_FINAL_RENDERED_CAM_COORD = 0x13D4BE90ACAD1FDAull;
constexpr uint64_t GET_FINAL_RENDERED_CAM_ROT = 0x7A22D9359FD97A42ull;      // i32 order -> v3
constexpr uint64_t CREATE_CAMERA_WITH_PARAMS = 0xD81D29F467466460ull;       // u32, v3, v3, f32 fov deg, b, i32 -> i32
constexpr uint64_t SET_CAM_COORD = 0x611B6219061182BEull;                   // i32, v3, b
constexpr uint64_t SET_CAM_ROT = 0xF52878E69C20597Eull;                     // i32, v3, i32 order, b
constexpr uint64_t SET_CAM_ACTIVE = 0x9EC7FF3778D6A435ull;                  // i32, b
constexpr uint64_t RENDER_SCRIPT_CAMS = 0x1B6BD1B0CCD7EE98ull;              // b, b, i32, b, b, i32
constexpr uint64_t DESTROY_CAM = 0x2802AEBAB1981F49ull;                     // i32, b
constexpr uint32_t kScriptedCamera = 0x019286A9u;                           // joaat32("DEFAULT_SCRIPTED_CAMERA")
// RENDER_SCRIPT_CAMS left the gameplay camera on screen (run whoopspin3), so script cameras are switched on through the
// script camera director as Z-ROX does (zrox-layout game.rs: CAM_SCRIPT_DIRECTOR, CAM_DIRECTOR_START/STOP_RENDERING).
constexpr uintptr_t kRvaCamDirector = 0x04EE7630u, kRvaCamStart = 0x05B7EDC0u, kRvaCamStop = 0x018EDFA0u;
constexpr size_t kCamRenderState = 600;  // in the director: 0 blending in, 1 rendering, 2 blending out, 3 off
constexpr uint8_t kCamDirectorSig[8] = {0x48, 0x8b, 0x05, 0xb9, 0x76, 0xb1, 0x04, 0xc3};
constexpr uint8_t kCamStartSig[12] = {0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x20, 0x85, 0xd2};
constexpr uint8_t kCamStopSig[12] = {0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28};
constexpr double kStill = 2.0;  // follow: seconds the scripted camera stands still first (the reference)
constexpr uint64_t GET_SCREEN_COORD_FROM_WORLD_COORD = 0x3374F13934AF2850ull;  // v3, f32*, f32* -> b
constexpr uint64_t GET_ACTUAL_SCREEN_RESOLUTION = 0xB7AE79EB148BBA50ull;       // i32*, i32*
constexpr uint64_t GET_MODEL_DIMENSIONS = 0x2FAB58182347222Aull;  // u64, v3*, v3* (16-byte aligned: vmovaps)
constexpr uint64_t START_EXPENSIVE_SYNCHRONOUS_SHAPE_TEST_LOS_PROBE = 0x5CE1AA79C886F927ull;  // v3, v3, i32, h, i32 -> i32
constexpr uint64_t GET_SHAPE_TEST_RESULT = 0xAEF704E212175383ull;  // i32, i32*, v3*, v3*, h*, b -> i32 (2 = ready)
constexpr uint64_t GET_INTERIOR_FROM_ENTITY = 0xA89B909E4BE89767ull;            // h -> i32
constexpr uint64_t GET_INTERIOR_LOCATION_AND_NAMEHASH = 0xC3D4FD797BAE1782ull;  // i32, v3*, hash*
constexpr uint64_t GET_ROOM_KEY_FROM_ENTITY = 0x14AD5039F891B91Full;            // h -> hash
constexpr uint64_t GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD = 0x9CE61954D5D63565ull;  // v3, f32*, v3* -> b (first surface below)

// ---- game image and task helpers (1.0.2.1, as vise-menu v0.3.2) --------------------------------------------------
constexpr uint32_t kImageSize = 0x0B06D000u;
constexpr uint32_t kTimestamp = 1794606036u;  // 0x6AF783D4
constexpr uintptr_t kRvaTaskPin = 0x0381A110u;
constexpr uintptr_t kRvaTaskUnpin = 0x0205D410u;
constexpr uint8_t kPinSig[16] = {0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57,
                                 0x53, 0x48, 0x83, 0xEC, 0x38, 0x48, 0x89, 0xD7};
constexpr uint8_t kUnpinSig[19] = {0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48,
                                   0x83, 0xEC, 0x28, 0x83, 0x39, 0x00, 0x48, 0x89, 0xCE};
constexpr uint64_t kObjectTaskType = 0x5A67CA801EB43EC7ull;

constexpr float kPi = 3.14159265358979f;
constexpr ULONGLONG kSettleMs = 3000, kLoadTimeoutMs = 20000, kAliveSeconds = 15, kShotHoldMs = 2000;

// ---- model key: low 64 bits of MurmurHash3 x64_128 (seed 0) of the lowercase name, '\' -> '/' ---------------------
constexpr uint64_t rotl(uint64_t x, int r) { return (x << r) | (x >> (64 - r)); }
constexpr uint64_t fmix(uint64_t k) {
    k ^= k >> 33, k *= 0xff51afd7ed558ccdull, k ^= k >> 33, k *= 0xc4ceb9fe1a85ec53ull, k ^= k >> 33;
    return k;
}
constexpr uint64_t model_key(std::string_view s) {
    constexpr uint64_t c1 = 0x87c37b91114253d5ull, c2 = 0x4cf5ad432745937full;
    auto at = [&](size_t i) -> uint64_t {
        char c = s[i];
        if (c >= 'A' && c <= 'Z') c = static_cast<char>(c + 32);
        if (c == '\\') c = '/';
        return static_cast<uint8_t>(c);
    };
    auto le = [&](size_t i) {
        uint64_t v = 0;
        for (int b = 7; b >= 0; --b) v = (v << 8) | at(i + b);
        return v;
    };
    const size_t n = s.size(), nb = n / 16, t = nb * 16, rem = n & 15;
    uint64_t h1 = 0, h2 = 0;
    for (size_t i = 0; i < nb; ++i) {
        uint64_t k1 = le(i * 16), k2 = le(i * 16 + 8);
        k1 *= c1, k1 = rotl(k1, 31), k1 *= c2, h1 ^= k1;
        h1 = rotl(h1, 27), h1 += h2, h1 = h1 * 5 + 0x52dce729;
        k2 *= c2, k2 = rotl(k2, 33), k2 *= c1, h2 ^= k2;
        h2 = rotl(h2, 31), h2 += h1, h2 = h2 * 5 + 0x38495ab5;
    }
    uint64_t k1 = 0, k2 = 0;
    for (size_t i = rem; i > 8; --i) k2 ^= at(t + i - 1) << ((i - 9) * 8);
    if (rem > 8) k2 *= c2, k2 = rotl(k2, 33), k2 *= c1, h2 ^= k2;
    for (size_t i = rem < 8 ? rem : 8; i > 0; --i) k1 ^= at(t + i - 1) << ((i - 1) * 8);
    if (rem > 0) k1 *= c1, k1 = rotl(k1, 31), k1 *= c2, h1 ^= k1;
    h1 ^= n, h2 ^= n, h1 += h2, h2 += h1, h1 = fmix(h1), h2 = fmix(h2), h1 += h2;
    return h1;
}
// Self-check against vise-skate's verified key (board.cpp kModel) and its case/slash folding.
static_assert(model_key("mint_skateboards_dsp_01a") == 0x6EFFD188BE34A35Cull);
static_assert(model_key("MINT_Skateboards_DSP_01A") == 0x6EFFD188BE34A35Cull);

// ---- state -------------------------------------------------------------------------------------------------------
enum class St { wait, step, check, load, submit, task, hold, tp, follow, alive, done };
enum class Op { spawn, at, tp, freeze, spin, follow, collide, wait, shot, where, cam };
constexpr int kMaxModels = 32, kMaxSteps = 32, kMaxBlock = 8, kMaxSamples = 8192;
struct Model {
    char name[64];
    uint64_t key;
    float off[3];  // metres in the anchor's frame: right, forward, up; added to the model's slot
    bool created;
    vise::NativeHandle obj;
    int step;  // the step that creates it
};
struct Step {
    Op op;
    int line, first, count;  // models g.m[first, first + count) are created before the step acts
    float v[5];              // at/tp: x y z heading(rad) [at: v[4] 1 = z from the ground below]; cam: x y z pitch heading(rad); freeze: on; follow: dx dy dz seconds; spin: rev/s scale; wait: s
    float hub[4][4];         // spin: hub x y z (game axes, metres at scale 1) and +1 ccw / -1 cw seen from above
    char path;               // follow: 0 gameplay camera, 'o' orbit (p = radius m, deg/s), 'l' line (p = m/s, climb deg)
    float p[2];
    char tag[32];  // shot
};
// shortcut: one spin turns at a time (a later spin takes over), make it an array when two drones must turn.
struct Spin {  // runs every tick from its step to the end of the run
    bool on;
    int body;
    float revs, scale, last;
    double t0, next_log;
    int ticks;
    float move, h, d, err_max, step_max;  // move: sideways swing amplitude (m), h body heading, d last swing offset
    vise::Vec3 base;                      // body position at the start
};
// World position of a hub offset (body axes: x right, y forward, z up) on a body at `at` with heading h (radians).
vise::Vec3 hub_world(vise::Vec3 at, float h, const float* hub, float scale) {
    const float c = std::cos(h), s = std::sin(h), x = hub[0] * scale, y = hub[1] * scale;
    return {at.x + c * x - s * y, at.y + s * x + c * y, at.z + hub[2] * scale};
}
struct Follow {
    int model, cam, f0, f_last, ticks, same_frame, skipped, n_ref, n, offscreen, restarts;
    double t0;
    bool shot, ref_shot;
    vise::Vec3 centre;
    float yaw0, w, h;
};
struct State {
    const vise_host_api_v1* host = nullptr;
    St st = St::wait;
    Model m[kMaxModels] = {{"mint_skateboards_dsp_01a", 0, {}, false, {}, 0}};
    Step s[kMaxSteps] = {{Op::spawn, 0, 0, 1, {}, {}, 0, {}, ""}};
    int nm = 1, ns = 1, si = 0, cur = 0, created = 0;
    bool phase = false;  // models of s[si] already created
    bool abs = false, freeze = true;
    vise::Vec3 anchor{};
    float anchor_h = 0, face = 0;
    char first_fail[160] = "";
    uint64_t key = 0;  // key of m[cur]
    uintptr_t base = 0;
    ULONGLONG ready_since = 0, t0 = 0, next_request = 0, next_alive = 0, hold_until = 0, moved_at = 0;
    int retries = 0, frames = 0, alive_n = 0, ok_n = 0;
    bool moved = false;
    int32_t cached_slot = -1, tls_slot = -1;
    uintptr_t scan_prog = 0, scan_tab = 0;
    uint32_t scan_range = 0, scan_next = 0, token = 0;
    uint64_t holder[4] = {};
    uint32_t strong = 0;
    vise::NativeHandle ped{}, obj{};
    Spin spin{};
    Follow fo{};
    int still_cam = -1;  // `cam`: kept rendering every tick (the game switches script cameras off now and then)
};
State g;
float g_samples[kMaxSamples][2];  // follow: on-screen prop position in pixels per tick
struct alignas(16) Out {  // out-pointer target: natives store 16-byte vectors with aligned stores
    float x, y, z, w;
};

double qsec() {  // QueryPerformanceCounter seconds
    static LARGE_INTEGER f{};
    LARGE_INTEGER c;
    if (!f.QuadPart) QueryPerformanceFrequency(&f);
    QueryPerformanceCounter(&c);
    return static_cast<double>(c.QuadPart) / static_cast<double>(f.QuadPart);
}
const double g_t_load = qsec();

void logf(const char* fmt, ...) {
    char buf[256];  // vise.log line limit
    const int k = std::snprintf(buf, sizeof(buf), "[%9.3f] ", qsec() - g_t_load);
    va_list ap;
    va_start(ap, fmt);
    std::vsnprintf(buf + k, sizeof(buf) - k, fmt, ap);
    va_end(ap);
    vise::Host(g.host).log(VISE_LOG_INFO, buf);
}

// Whole run over (no image, native host error, task machinery): no later item could do better.
void fail(const char* why) {
    logf("ZDRSPAWN FAIL %s", why);
    g.st = St::done, g.spin.on = false;
}
void note_fail(const char* what, const char* why) {
    if (!g.first_fail[0]) std::snprintf(g.first_fail, sizeof(g.first_fail), "%s: %s", what, why);
}
// This step failed; the next one still runs. "[" after ZDRSPAWN keeps it out of a log watcher's (done|FAIL) end marker.
void step_fail(const char* why) {
    logf("ZDRSPAWN [step %d line %d] fail: %s", g.si, g.s[g.si].line, why);
    char w[24];
    std::snprintf(w, sizeof(w), "line %d", g.s[g.si].line);
    note_fail(w, why);
}
void next_step() { ++g.si, g.phase = false, g.st = St::step; }
// The next model of this step, or back to the step to act on its models.
void next_model() { g.st = ++g.cur < g.s[g.si].first + g.s[g.si].count ? St::check : St::step; }
void model_fail(const char* why) {
    logf("ZDRSPAWN [%d %s] fail: %s", g.cur, g.m[g.cur].name, why);
    note_fail(g.m[g.cur].name, why);
    next_model();
}
// After the last step: alive checks over 15 s when anything was created, then done, or FAIL on any failed item.
void end_run() {
    if (!g.first_fail[0]) return logf("ZDRSPAWN done created=%d/%d", g.created, g.nm), void(g.st = St::done);
    char b[200];
    std::snprintf(b, sizeof(b), "created=%d/%d first: %s", g.created, g.nm, g.first_fail);
    fail(b);
}
void finish() {
    if (!g.created) return end_run();
    g.alive_n = 0, g.next_alive = GetTickCount64() + 1000, g.st = St::alive;
}

// ---- geometry (testable offline) ---------------------------------------------------------------------------------
vise::Vec3 add(vise::Vec3 a, vise::Vec3 b, float k = 1) { return {a.x + b.x * k, a.y + b.y * k, a.z + b.z * k}; }
// Right, forward, up of a rotation (x pitch, z yaw, radians; roll ignored). GTA forward at yaw h is (-sin h, cos h).
void basis(vise::Vec3 rot, vise::Vec3& r, vise::Vec3& f, vise::Vec3& u) {
    const float cp = std::cos(rot.x), sp = std::sin(rot.x), cy = std::cos(rot.z), sy = std::sin(rot.z);
    r = {cy, sy, 0}, f = {-sy * cp, cy * cp, sp}, u = {sy * sp, -cy * sp, cp};
}
// Scripted camera at time t (motion starts after kStill s of standing still, the reference): orbit around the centre
// looking at it, or a straight line along yaw0. Pitch 0.
void cam_path(const Step& s, const Follow& f, double t, vise::Vec3& pos, vise::Vec3& rot) {
    const float tm = static_cast<float>(t > kStill ? t - kStill : 0.0);
    if (s.path == 'o') {
        const float a = f.yaw0 - kPi / 2 + s.p[1] * kPi / 180 * tm;  // start behind the centre as seen at yaw0
        pos = {f.centre.x + s.p[0] * std::cos(a), f.centre.y + s.p[0] * std::sin(a), f.centre.z};
        rot = {0, 0, a + kPi / 2};
    } else {
        rot = {0, 0, f.yaw0};  // from 2 m behind the player, looking forward, travelling forward climbing p[1] degrees
        const float c = s.p[1] * kPi / 180;
        pos = add(add(f.centre, {-std::sin(f.yaw0), std::cos(f.yaw0), 0}, -2),
                  {-std::sin(f.yaw0) * std::cos(c), std::cos(f.yaw0) * std::cos(c), std::sin(c)}, s.p[0] * tm);
    }
}
// Distance of each sample from the mean of the first n_ref (the still camera): mean, max, standard deviation, over
// the samples after them (all of them when n_ref covers everything).
void dev_stats(const float (*p)[2], int n_ref, int n, float& mean, float& mx, float& sd) {
    double rx = 0, ry = 0, s = 0, s2 = 0;
    for (int i = 0; i < n_ref; ++i) rx += p[i][0], ry += p[i][1];
    rx /= n_ref > 0 ? n_ref : 1, ry /= n_ref > 0 ? n_ref : 1;
    const int from = n_ref < n ? n_ref : 0;
    mean = mx = sd = 0;
    for (int i = from; i < n; ++i) {
        const double d = std::hypot(p[i][0] - rx, p[i][1] - ry);
        s += d, s2 += d * d, mx = d > mx ? static_cast<float>(d) : mx;
    }
    if (n - from <= 0) return;
    mean = static_cast<float>(s / (n - from));
    sd = static_cast<float>(std::sqrt(std::fmax(0.0, s2 / (n - from) - (s / (n - from)) * (s / (n - from)))));
}

// ---- guarded memory (vise-skate board.cpp) -----------------------------------------------------------------------
bool readable(uintptr_t a, size_t n) {
    if (a < 0x10000u || a > 0x00007FFFFFFEFFFFull - n) return false;
    MEMORY_BASIC_INFORMATION mbi{};
    if (!VirtualQuery(reinterpret_cast<const void*>(a), &mbi, sizeof(mbi)) || mbi.State != MEM_COMMIT) return false;
    constexpr DWORD kRead = PAGE_READONLY | PAGE_READWRITE | PAGE_WRITECOPY | PAGE_EXECUTE_READ |
                            PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY;
    if ((mbi.Protect & (PAGE_GUARD | PAGE_NOACCESS)) || !(mbi.Protect & kRead)) return false;
    return a + n <= reinterpret_cast<uintptr_t>(mbi.BaseAddress) + mbi.RegionSize;
}
bool seh_copy(void* dst, const void* src, size_t n) noexcept {
    __try {
        std::memcpy(dst, src, n);
        return true;
    } __except (EXCEPTION_EXECUTE_HANDLER) {
        return false;
    }
}
bool rd(uintptr_t a, void* dst, size_t n) { return readable(a, n) && seh_copy(dst, reinterpret_cast<const void*>(a), n); }
template <class T>
bool rd(uintptr_t a, T& v) { return rd(a, &v, sizeof(T)); }
bool exec_at(uintptr_t a) {
    MEMORY_BASIC_INFORMATION mbi{};
    constexpr DWORD kExec = PAGE_EXECUTE | PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY;
    return VirtualQuery(reinterpret_cast<const void*>(a), &mbi, sizeof(mbi)) && mbi.State == MEM_COMMIT &&
           !(mbi.Protect & (PAGE_GUARD | PAGE_NOACCESS)) && (mbi.Protect & kExec);
}
bool sig_at(uintptr_t a, const uint8_t* sig, size_t n) {
    uint8_t b[32] = {};
    return n <= sizeof(b) && exec_at(a) && rd(a, b, n) && std::memcmp(b, sig, n) == 0;
}
bool pe_matches(uintptr_t base) {
    IMAGE_DOS_HEADER dos{};
    if (!rd(base, dos) || dos.e_magic != IMAGE_DOS_SIGNATURE || dos.e_lfanew < 0 || dos.e_lfanew > 0x1000) return false;
    IMAGE_NT_HEADERS64 nt{};
    return rd(base + static_cast<uintptr_t>(dos.e_lfanew), nt) && nt.Signature == IMAGE_NT_SIGNATURE &&
           nt.OptionalHeader.Magic == IMAGE_NT_OPTIONAL_HDR64_MAGIC && nt.OptionalHeader.SizeOfImage == kImageSize &&
           nt.FileHeader.TimeDateStamp == kTimestamp;
}
// The 1.0.2.1 image (game_scarlett_master.exe, or larp-image-*.dll under Larp): loader list first, then a VM walk.
uintptr_t find_image() {
    HMODULE mods[1024];
    DWORD need = 0;
    if (K32EnumProcessModules(GetCurrentProcess(), mods, sizeof(mods), &need))
        for (DWORD i = 0, n = need / sizeof(HMODULE) < 1024 ? need / sizeof(HMODULE) : 1024; i < n; ++i)
            if (pe_matches(reinterpret_cast<uintptr_t>(mods[i]))) return reinterpret_cast<uintptr_t>(mods[i]);
    uintptr_t cur = 0x10000u;
    MEMORY_BASIC_INFORMATION mbi{};
    while (VirtualQuery(reinterpret_cast<const void*>(cur), &mbi, sizeof(mbi))) {
        const uintptr_t b = reinterpret_cast<uintptr_t>(mbi.BaseAddress), next = b + mbi.RegionSize;
        if (mbi.State == MEM_COMMIT && mbi.AllocationBase == mbi.BaseAddress &&
            !(mbi.Protect & (PAGE_GUARD | PAGE_NOACCESS)) && pe_matches(b))
            return b;
        if (next <= cur) break;
        cur = next;
    }
    return 0;
}

// ---- script program, object task token, task pin (vise-skate board.cpp) -----------------------------------------
uintptr_t tls_block(int32_t slot) {
    if (slot < 0 || slot >= 128) return 0;
    const uintptr_t arr = static_cast<uintptr_t>(__readgsqword(0x58));
    uintptr_t blk = 0;
    return arr >= 0x10000u && rd(arr + static_cast<uintptr_t>(slot) * 8u, blk) && blk >= 0x10000u ? blk : 0;
}
uintptr_t seh_call_getter(uintptr_t fn, uintptr_t ctx) noexcept {
    __try {
        return reinterpret_cast<uintptr_t (*)(uintptr_t)>(fn)(ctx);
    } __except (EXCEPTION_EXECUTE_HANDLER) {
        return 0;
    }
}
uintptr_t program_at(int32_t slot) {
    const uintptr_t blk = tls_block(slot);
    uintptr_t ctx = 0, fb = 0, cf = 0, vt = 0, fn = 0;
    if (!blk || !rd(blk + 0x1478u, ctx) || ctx < 0x10000u) return 0;
    if (!rd(ctx + 0x40u, fb) || !rd(ctx + 0x48u, cf) || fb < 0x10000u || cf < fb) return 0;
    if (!rd(ctx, vt) || vt < g.base || vt >= g.base + kImageSize) return 0;
    if (!rd(vt + 0x20u, fn) || fn < g.base || fn >= g.base + kImageSize || !exec_at(fn)) return 0;
    const uintptr_t prog = seh_call_getter(fn, ctx);
    uint32_t count = 0;
    uintptr_t tab = 0;
    if (prog < 0x10000u || !rd(prog + 0x144u, count) || count == 0 || count > 64 || !rd(prog + 0x148u, tab) ||
        !readable(tab, 24))
        return 0;
    return prog;
}
uintptr_t current_program(int32_t& slot) {
    if (g.cached_slot >= 0)
        if (const uintptr_t p = program_at(g.cached_slot)) return slot = g.cached_slot, p;
    for (int32_t k = 0; k < 128; ++k)
        if (const uintptr_t p = program_at(k)) return g.cached_slot = slot = k, p;
    return slot = -1, 0;
}
// Token = type-table base + index of the record whose type hash is kObjectTaskType; scan resumes across ticks.
uint32_t object_token(int32_t& slot, const char*& why) {
    const uintptr_t prog = current_program(slot);
    if (!prog) return why = "no_tls_prog", 0;
    uintptr_t tab = 0;
    uint32_t count = 0;
    if (!rd(prog + 0x148u, tab) || !rd(prog + 0x144u, count) || count == 0 || count > 64) return why = "no_tls_prog", 0;
    if (g.scan_prog != prog || g.scan_tab != tab)
        g.scan_prog = prog, g.scan_tab = tab, g.scan_range = 0, g.scan_next = 0, g.token = 0;
    if (g.token) return g.token;
    constexpr uint32_t kStride = 136, kBatch = 64;
    static uint8_t buf[kBatch * kStride];
    uint32_t batches = 0;
    for (; g.scan_range < count; ++g.scan_range, g.scan_next = 0) {
        struct Row {
            uintptr_t mod;
            uint64_t reserved;
            uint32_t base, end;
        } e{};
        uintptr_t recs = 0;
        if (!rd(tab + g.scan_range * sizeof(Row), e) || e.mod < 0x10000u || e.end <= e.base ||
            e.end - e.base > 200000u || !rd(e.mod + 0x30u, recs) || recs < 0x10000u)
            continue;
        for (uint32_t t = g.scan_next > e.base ? g.scan_next : e.base; t < e.end; t += kBatch) {
            if (batches++ >= 24) return g.scan_next = t, why = "no_task_token(scanning)", 0;
            const uint32_t n = e.end - t < kBatch ? e.end - t : kBatch;
            if (!rd(recs + static_cast<uintptr_t>(t - e.base) * kStride, buf, static_cast<size_t>(n) * kStride)) break;
            for (uint32_t i = 0; i < n; ++i) {
                uint64_t h = 0;
                std::memcpy(&h, buf + static_cast<size_t>(i) * kStride + 0x10u, 8);
                if (h == kObjectTaskType) return g.token = t + i;
            }
        }
    }
    g.scan_range = 0, g.scan_next = 0;
    return why = "no_task_token(absent)", 0;
}
bool seh_pin(uintptr_t task) noexcept {
    std::memset(g.holder, 0, sizeof(g.holder));
    __try {
        reinterpret_cast<void (*)(void*, void*)>(g.base + kRvaTaskPin)(g.holder, reinterpret_cast<void*>(task));
        return true;
    } __except (EXCEPTION_EXECUTE_HANDLER) {
        std::memset(g.holder, 0, sizeof(g.holder));
        return false;
    }
}
bool seh_unpin() noexcept {
    __try {
        reinterpret_cast<void (*)(void*, void*)>(g.base + kRvaTaskUnpin)(g.holder, nullptr);
        return true;
    } __except (EXCEPTION_EXECUTE_HANDLER) {
        return false;
    }
}
uintptr_t resolve_strong(int32_t slot, uint32_t h) {
    const uintptr_t blk = tls_block(slot);
    uintptr_t heap = 0, slots = 0;
    uint32_t stride = 0;
    uint64_t tagged = 0;
    if (!h || !blk || !rd(blk + 0x1470u, heap) || heap < 0x10000u || !rd(heap + 0x1610u, slots) || slots < 0x10000u ||
        !rd(heap + 0x161Cu, stride) || stride < 8 || stride > 0x1000)
        return 0;
    if (!rd(slots + static_cast<uintptr_t>((h >> 4) & 0xFFFFFFu) * stride, tagged)) return 0;
    return static_cast<uintptr_t>(tagged & 0x00FFFFFFFFFFFFFFull);
}

// ---- native wrappers: any host error ends the run with a FAIL line ----------------------------------------------
bool nat(uint64_t hash, vise::NativeCall& c, const char* what) {
    const vise_status_t st = vise::Host(g.host).invoke_native(hash, c);
    if (st == VISE_OK) return true;
    char b[96];
    std::snprintf(b, sizeof(b), "native %s status %s", what, vise_status_name(st));
    fail(b);
    return false;
}
#define CALL(hash, c) nat(hash, c, #hash)
bool ent_bool(uint64_t hash, const char* what, vise::NativeHandle h, bool& out) {
    vise::NativeCall c;
    c.push_handle(h);
    return nat(hash, c, what) ? (out = c.return_bool(0), true) : false;
}
bool model_bool(uint64_t hash, const char* what, bool& out) {
    vise::NativeCall c;
    c.push_u64(g.key);
    return nat(hash, c, what) ? (out = c.return_bool(0), true) : false;
}
bool coords(vise::NativeHandle h, vise::Vec3& v) {
    vise::NativeCall c;
    c.push_handle(h);
    c.push_bool(false);
    return CALL(GET_ENTITY_COORDS, c) ? (v = c.return_vec3(0), true) : false;
}
bool finite(vise::Vec3 v) { return std::isfinite(v.x) && std::isfinite(v.y) && std::isfinite(v.z); }

// Player ped exists, alive, screen not faded, no player switch, real coordinates (front end has none of these).
bool player_in_world(bool& ok) {
    ok = false;
    vise::NativeCall c;
    if (!CALL(PLAYER_PED_ID, c)) return false;
    g.ped = c.return_handle(0);
    if (!g.ped.valid()) return true;
    bool exists = false, dead = true, faded = true, sw = true;
    if (!ent_bool(DOES_ENTITY_EXIST, "DOES_ENTITY_EXIST", g.ped, exists)) return false;
    if (!exists) return true;
    if (!ent_bool(IS_ENTITY_DEAD, "IS_ENTITY_DEAD", g.ped, dead)) return false;
    vise::NativeCall f, s;
    if (!CALL(IS_SCREEN_FADED_OUT, f) || !CALL(IS_PLAYER_SWITCH_IN_PROGRESS, s)) return false;
    faded = f.return_bool(0), sw = s.return_bool(0);
    vise::Vec3 at{};
    if (!coords(g.ped, at)) return false;
    ok = !dead && !faded && !sw && finite(at) && (at.x != 0.0f || at.y != 0.0f || at.z != 0.0f);
    return true;
}

// Small native helpers for the script modes; false = the host failed (run ended by nat()).
bool vec_call(uint64_t hash, const char* what, vise::Vec3& out, int order = -1) {
    vise::NativeCall c;
    if (order >= 0) c.push_i32(order);
    return nat(hash, c, what) ? (out = c.return_vec3(0), true) : false;
}
bool set_coords(vise::NativeHandle h, vise::Vec3 v) {
    vise::NativeCall c;
    c.push_handle(h), c.push_vec3(v), c.push_bool(false), c.push_bool(false), c.push_bool(false), c.push_f32(0);
    return CALL(SET_ENTITY_COORDS_NO_OFFSET, c);
}
bool set_rot(vise::NativeHandle h, vise::Vec3 r) {
    vise::NativeCall c;
    c.push_handle(h), c.push_vec3(r), c.push_i32(2), c.push_bool(false);
    return CALL(SET_ENTITY_ROTATION, c);
}
bool freeze(vise::NativeHandle h, bool on) {
    vise::NativeCall c;
    c.push_handle(h), c.push_bool(on);
    return CALL(FREEZE_ENTITY_POSITION, c);
}
bool screen_xy(vise::Vec3 v, float& x, float& y, bool& on) {
    Out sx{}, sy{};
    vise::NativeCall c;
    c.push_vec3(v), c.push_u64(reinterpret_cast<uintptr_t>(&sx)), c.push_u64(reinterpret_cast<uintptr_t>(&sy));
    if (!CALL(GET_SCREEN_COORD_FROM_WORLD_COORD, c)) return false;
    return on = c.return_bool(0), x = sx.x * g.fo.w, y = sy.x * g.fo.h, true;
}

// ---- steps after their models exist ------------------------------------------------------------------------------
void spin_tick();
void spin_start(const Step& s) {
    if (!g.m[s.first].created) return step_fail("spin: body not created");
    for (int i = 1; i < 5; ++i) {
        const Model& p = g.m[s.first + i];
        if (!p.created) continue;
        vise::NativeCall c;
        c.push_handle(p.obj), c.push_bool(false), c.push_bool(false), c.push_bool(false);
        if (!CALL(SET_ENTITY_COLLISION, c)) return;  // stay frozen: placed by script every tick
    }
    vise::NativeCall hc;
    hc.push_handle(g.m[s.first].obj);
    vise::Vec3 base{};
    if (!CALL(GET_ENTITY_HEADING, hc) || !coords(g.m[s.first].obj, base)) return;
    g.spin = {true, s.first, s.v[0], s.v[1], 0, qsec(), 1, 0, s.v[2], hc.return_f32(0), 0, 0, 0, base};
    spin_tick();
    logf("ZDRSPAWN SPIN start body=%s prop=%s rev/s=%.2f scale=%.2f move=%.2f m heading=%.1f deg by "
         "SET_ENTITY_COORDS_NO_OFFSET + SET_ENTITY_HEADING each tick", g.m[s.first].name, g.m[s.first + 1].name, s.v[0], s.v[1], s.v[2],
         g.spin.h * 180 / kPi);
}
// Each prop placed at its hub on the body position of this tick, heading = body heading +- angle. ATTACH_ENTITY_TO_ENTITY
// (bone 0, offset, rotation) left the props where they were created in 1.0.2.1 (run whoopspin1, 2026-12-10).
// The angle comes from the clock, not the tick count.
void spin_tick() {
    Spin& p = g.spin;
    if (!p.on) return;
    const Step& s = g.s[g.m[p.body].step];
    const double t = qsec() - p.t0;
    const float a = static_cast<float>(std::fmod(t * p.revs, 1.0) * 2 * kPi);
    vise::Vec3 body = p.base;
    if (p.move > 0) {  // body swings along its right axis at 0.5 Hz: do the props keep their hubs while it moves?
        const float d = p.move * std::sin(static_cast<float>(t) * kPi);
        body = {p.base.x + std::cos(p.h) * d, p.base.y + std::sin(p.h) * d, p.base.z};
        if (!set_coords(g.m[p.body].obj, body)) return;
        p.step_max = std::max(p.step_max, std::fabs(d - p.d)), p.d = d;
    }
    for (int i = 0; i < 4; ++i) {
        const Model& m = g.m[p.body + 1 + i];
        if (!m.created) continue;
        vise::NativeCall c;
        c.push_handle(m.obj), c.push_f32(p.h + (s.hub[i][3] >= 0 ? a : -a));
        if (!set_coords(m.obj, hub_world(body, p.h, s.hub[i], p.scale)) || !CALL(SET_ENTITY_HEADING, c)) return;
    }
    // Hub check on prop 0: its read-back position against the hub on the body position set this tick.
    const Model& p0 = g.m[p.body + 1];
    const Step& sb = g.s[g.m[p.body].step];
    vise::Vec3 pp{};
    if (p0.created && coords(p0.obj, pp)) {
        const vise::Vec3 w = hub_world(body, p.h, sb.hub[0], p.scale);
        p.err_max = std::max(p.err_max, std::hypot(pp.x - w.x, pp.y - w.y, pp.z - w.z));
    }
    ++p.ticks;
    if (t < p.next_log) return void(p.last = a);
    float step = (a - p.last) * 180 / kPi;
    step += step < 0 ? 360 : 0;
    bool exists = false;
    if (!ent_bool(DOES_ENTITY_EXIST, "DOES_ENTITY_EXIST", g.m[p.body].obj, exists)) return;
    vise::NativeCall ph;  // prop 0 heading relative to the body: tells whether the attach rotation is in radians
    ph.push_handle(p0.obj);
    if (!CALL(GET_ENTITY_HEADING, ph)) return;
    float rel = (ph.return_f32(0) - p.h) * 180 / kPi;
    rel += rel < 0 ? 360 : 0;
    logf("ZDRSPAWN SPIN t=%.2f ticks=%d angle=%.1f deg step=%.1f deg/tick prop0_rel_heading=%.1f deg "
         "hub_err_max=%.4f m body_step_max=%.4f m body_exists=%d", t, p.ticks, a * 180 / kPi, step,
         std::fmod(rel, 360.0f), p.err_max, p.step_max, exists ? 1 : 0);
    p.ticks = 0, p.next_log += 1, p.last = a, p.err_max = 0, p.step_max = 0;
}

void collide(const Step& s) {
    const Model& m = g.m[s.first];
    if (!m.created) return step_fail("collide: prop not created");
    Out mn{}, mx{};
    vise::NativeCall d;
    d.push_u64(m.key), d.push_u64(reinterpret_cast<uintptr_t>(&mn)), d.push_u64(reinterpret_cast<uintptr_t>(&mx));
    bool col = false;
    if (!CALL(GET_MODEL_DIMENSIONS, d) ||
        !ent_bool(HAS_COLLISION_LOADED_AROUND_ENTITY, "HAS_COLLISION_LOADED_AROUND_ENTITY", m.obj, col))
        return;
    logf("ZDRSPAWN COLLIDE %s min=%.3f,%.3f,%.3f max=%.3f,%.3f,%.3f collision_loaded_around=%d", m.name, mn.x, mn.y,
         mn.z, mx.x, mx.y, mx.z, col ? 1 : 0);
    // Rays along the thinner horizontal axis (through a gate): the middle (opening), near the top, bottom and one side.
    const float lo[3] = {mn.x, mn.y, mn.z}, hi[3] = {mx.x, mx.y, mx.z};
    const int a = hi[0] - lo[0] < hi[1] - lo[1] ? 0 : 1, b = 1 - a;
    const struct {
        const char* what;
        float bf, zf;
    } rays[] = {{"opening", 0.5f, 0.5f}, {"top_bar", 0.5f, 0.97f}, {"bottom_bar", 0.5f, 0.03f}, {"side_bar", 0.03f, 0.5f}};
    for (const auto& r : rays) {
        float p0[3], p1[3];
        p0[b] = p1[b] = lo[b] + r.bf * (hi[b] - lo[b]), p0[2] = p1[2] = lo[2] + r.zf * (hi[2] - lo[2]);
        p0[a] = lo[a] - 1, p1[a] = hi[a] + 1;
        vise::Vec3 w0{}, w1{};
        vise::NativeCall o0, o1, pr;
        o0.push_handle(m.obj), o0.push_vec3({p0[0], p0[1], p0[2]});
        o1.push_handle(m.obj), o1.push_vec3({p1[0], p1[1], p1[2]});
        if (!CALL(GET_OFFSET_FROM_ENTITY_IN_WORLD_COORDS, o0) || !CALL(GET_OFFSET_FROM_ENTITY_IN_WORLD_COORDS, o1)) return;
        w0 = o0.return_vec3(0), w1 = o1.return_vec3(0);
        pr.push_vec3(w0), pr.push_vec3(w1), pr.push_i32(-1), pr.push_handle(g.ped), pr.push_i32(4);  // flags, options: vise-menu
        if (!CALL(START_EXPENSIVE_SYNCHRONOUS_SHAPE_TEST_LOS_PROBE, pr)) return;
        alignas(16) int32_t hit[4] = {};
        Out at{}, nrm{};
        alignas(16) uint64_t ent[2] = {};
        vise::NativeCall rs;
        rs.push_i32(pr.return_i32(0)), rs.push_u64(reinterpret_cast<uintptr_t>(hit));
        rs.push_u64(reinterpret_cast<uintptr_t>(&at)), rs.push_u64(reinterpret_cast<uintptr_t>(&nrm));
        rs.push_u64(reinterpret_cast<uintptr_t>(ent)), rs.push_bool(false);
        if (!CALL(GET_SHAPE_TEST_RESULT, rs)) return;
        logf("ZDRSPAWN COLLIDE ray=%s probe=%d status=%d hit=%d self=%d at=%.3f,%.3f,%.3f from=%.2f,%.2f,%.2f",
             r.what, pr.return_i32(0), rs.return_i32(0), hit[0], ent[0] == m.obj.lo && ent[1] == m.obj.hi, at.x, at.y,
             at.z, w0.x, w0.y, w0.z);
    }
}

// Player position, heading, interior, room and camera, for finding places (the mirror in Jason's house).
void where() {
    vise::Vec3 at{}, cp{}, cr{};
    vise::NativeCall h, in, rk;
    h.push_handle(g.ped), in.push_handle(g.ped), rk.push_handle(g.ped);
    if (!coords(g.ped, at) || !CALL(GET_ENTITY_HEADING, h) || !CALL(GET_INTERIOR_FROM_ENTITY, in) ||
        !CALL(GET_ROOM_KEY_FROM_ENTITY, rk) || !vec_call(GET_GAMEPLAY_CAM_COORD, "GET_GAMEPLAY_CAM_COORD", cp) ||
        !vec_call(GET_GAMEPLAY_CAM_ROT, "GET_GAMEPLAY_CAM_ROT", cr, 2))
        return;
    const int32_t interior = in.return_i32(0);
    Out loc{};
    alignas(16) uint64_t name[2] = {};
    if (interior) {
        vise::NativeCall l;
        l.push_i32(interior), l.push_u64(reinterpret_cast<uintptr_t>(&loc)), l.push_u64(reinterpret_cast<uintptr_t>(name));
        if (!CALL(GET_INTERIOR_LOCATION_AND_NAMEHASH, l)) return;
    }
    logf("ZDRSPAWN WHERE player=%.2f %.2f %.2f heading=%.1f deg interior=%d at %.2f %.2f %.2f name=%016llX room=%016llX",
         at.x, at.y, at.z, h.return_f32(0) * 180 / kPi, interior, loc.x, loc.y, loc.z,
         static_cast<unsigned long long>(name[0]), static_cast<unsigned long long>(rk.return_u64(0)));
    logf("ZDRSPAWN WHERE camera=%.2f %.2f %.2f rot=%.1f %.1f %.1f deg", cp.x, cp.y, cp.z, cr.x * 180 / kPi,
         cr.y * 180 / kPi, cr.z * 180 / kPi);
}

// Script cameras on or off through the director; returns its render state afterwards, -1 on a signature mismatch.
int script_cams(bool on, int* started = nullptr) {
    if (!sig_at(g.base + kRvaCamDirector, kCamDirectorSig, sizeof(kCamDirectorSig)) ||
        !sig_at(g.base + (on ? kRvaCamStart : kRvaCamStop), on ? kCamStartSig : kCamStopSig, sizeof(kCamStartSig)))
        return -1;
    const uintptr_t dir = reinterpret_cast<uintptr_t (*)()>(g.base + kRvaCamDirector)();
    uint32_t st = 0;
    if (!rd(dir + kCamRenderState, st)) return -1;
    if (on && st > 1 && started) ++*started;
    if (on ? st > 1 : st < 2) reinterpret_cast<void (*)(uintptr_t, uint32_t, uint8_t)>(g.base + (on ? kRvaCamStart : kRvaCamStop))(dir, 0, 1);
    return rd(dir + kCamRenderState, st) ? static_cast<int>(st) : -1;
}
void follow_start(const Step& s) {
    Follow& f = g.fo;
    f = {};
    f.model = s.first, f.cam = -1;
    if (!g.m[s.first].created) return step_fail("follow: prop not created"), next_step();
    alignas(16) int32_t w[4] = {}, h[4] = {};
    vise::NativeCall r, fc, hd, co;
    r.push_u64(reinterpret_cast<uintptr_t>(w)), r.push_u64(reinterpret_cast<uintptr_t>(h));
    hd.push_handle(g.ped);
    co.push_handle(g.m[s.first].obj), co.push_bool(false), co.push_bool(false), co.push_bool(false);  // no camera push
    if (!CALL(SET_ENTITY_COLLISION, co) || !CALL(GET_ACTUAL_SCREEN_RESOLUTION, r) || !CALL(GET_FRAME_COUNT, fc) ||
        !CALL(GET_ENTITY_HEADING, hd) || !coords(g.ped, f.centre))
        return;
    f.w = static_cast<float>(w[0] > 0 ? w[0] : 1920), f.h = static_cast<float>(h[0] > 0 ? h[0] : 1080);  // unread: assume 1080p
    f.f0 = f.f_last = fc.return_i32(0), f.yaw0 = hd.return_f32(0);
    if (s.path) {
        f.centre.z += s.path == 'o' ? 1.0f : 1.5f;
        vise::Vec3 pos{}, rot{};
        cam_path(s, f, 0, pos, rot);
        vise::NativeCall c, rc;
        c.push_u32(kScriptedCamera), c.push_vec3(pos), c.push_vec3(rot), c.push_f32(60), c.push_bool(true), c.push_i32(2);
        rc.push_bool(true), rc.push_bool(false), rc.push_i32(0), rc.push_bool(true), rc.push_bool(false), rc.push_i32(0);
        if (!CALL(CREATE_CAMERA_WITH_PARAMS, c)) return;
        f.cam = c.return_i32(0);
        if (f.cam < 0) return step_fail("follow: CREATE_CAMERA_WITH_PARAMS gave no camera"), next_step();
        vise::NativeCall ac;
        ac.push_i32(f.cam), ac.push_bool(true);
        if (!CALL(SET_CAM_ACTIVE, ac) || !CALL(RENDER_SCRIPT_CAMS, rc)) return;
        const int rs = script_cams(true);
        logf("ZDRSPAWN FOLLOW camera %d director render state %d (1 = on)", f.cam, rs);
        if (rs != 0 && rs != 1) return step_fail("follow: script camera not rendering"), next_step();
    }
    logf("ZDRSPAWN FOLLOW start %s offset %.2f %.2f %.2f for %.1f s camera=%s %.2f %.2f screen=%.0fx%.0f%s frame=%d",
         g.m[s.first].name, s.v[0], s.v[1], s.v[2], s.v[3], s.path == 'o' ? "orbit" : s.path == 'l' ? "line" : "gameplay",
         s.p[0], s.p[1], f.w, f.h, w[0] > 0 ? "" : "(fallback)", f.f0);
    f.t0 = qsec(), g.st = St::follow;
}
void follow_end() {
    Follow& f = g.fo;
    if (f.cam >= 0) {
        vise::NativeCall r, a, d;
        r.push_bool(false), r.push_bool(false), r.push_i32(0), r.push_bool(true), r.push_bool(false), r.push_i32(0);
        a.push_i32(f.cam), a.push_bool(false), d.push_i32(f.cam), d.push_bool(false);
        if (!CALL(RENDER_SCRIPT_CAMS, r) || !CALL(SET_CAM_ACTIVE, a) || !CALL(DESTROY_CAM, d)) return;
        logf("ZDRSPAWN FOLLOW director render state %d after stop (3 = off)", script_cams(false));
    }
    float mean = 0, mx = 0, sd = 0;
    dev_stats(g_samples, f.n_ref, f.n, mean, mx, sd);
    const int frames = f.f_last - f.f0;
    logf("ZDRSPAWN FOLLOW stats samples=%d ref=%d offscreen=%d ticks=%d frames=%d ticks_per_frame=%.3f same_frame=%d "
         "skipped_frames=%d dev_px mean=%.2f max=%.2f sd=%.2f camera_restarts=%d",
         f.n, f.n_ref, f.offscreen, f.ticks, frames, frames > 0 ? static_cast<double>(f.ticks) / frames : 0.0,
         f.same_frame, f.skipped, mean, mx, sd, f.restarts);
    if (!f.n) step_fail("follow: prop never on screen");
    next_step();
}
// One tick: this tick's camera pose (set on the scripted camera, or the gameplay camera's), the prop placed at the
// offset in that pose, then the read-backs. A locked prop keeps its screen position; lag and jitter move it.
void follow_tick() {
    Follow& f = g.fo;
    const Step& s = g.s[g.si];
    const double t = qsec() - f.t0;
    if (t > s.v[3]) return follow_end();
    vise::NativeCall fc;
    if (!CALL(GET_FRAME_COUNT, fc)) return;
    const int frame = fc.return_i32(0);
    if (f.ticks && frame == f.f_last) ++f.same_frame;
    if (f.ticks && frame > f.f_last + 1) f.skipped += frame - f.f_last - 1;
    f.f_last = frame, ++f.ticks;
    vise::Vec3 pos{}, rot{}, r{}, fw{}, u{};
    if (s.path) {
        cam_path(s, f, t, pos, rot);
        vise::NativeCall c, cr;
        c.push_i32(f.cam), c.push_vec3(pos), c.push_bool(false);
        cr.push_i32(f.cam), cr.push_vec3(rot), cr.push_i32(2), cr.push_bool(false);
        if (!CALL(SET_CAM_COORD, c) || !CALL(SET_CAM_ROT, cr)) return;
        script_cams(true, &f.restarts);  // the game switches script cameras off now and then (Z-ROX renews them too)
    } else if (!vec_call(GET_GAMEPLAY_CAM_COORD, "GET_GAMEPLAY_CAM_COORD", pos) ||
               !vec_call(GET_GAMEPLAY_CAM_ROT, "GET_GAMEPLAY_CAM_ROT", rot, 2)) {
        return;
    }
    basis(rot, r, fw, u);
    const vise::NativeHandle obj = g.m[f.model].obj;
    if (!set_coords(obj, add(add(add(pos, r, s.v[0]), fw, s.v[1]), u, s.v[2])) || !set_rot(obj, rot)) return;
    vise::Vec3 rc{}, rr{}, pp{};
    float sx = 0, sy = 0;
    bool on = false;
    if (!vec_call(GET_FINAL_RENDERED_CAM_COORD, "GET_FINAL_RENDERED_CAM_COORD", rc) ||
        !vec_call(GET_FINAL_RENDERED_CAM_ROT, "GET_FINAL_RENDERED_CAM_ROT", rr, 2) || !coords(obj, pp) ||
        !screen_xy(pp, sx, sy, on))
        return;
    LARGE_INTEGER q;
    QueryPerformanceCounter(&q);
    logf("ZDRSPAWN FOLLOW qpc=%lld f=%d cam=%.3f,%.3f,%.3f rcam=%.3f,%.3f,%.3f rrot=%.4f,%.4f,%.4f prop=%.3f,%.3f,%.3f "
         "scr=%.1f,%.1f on=%d",
         static_cast<long long>(q.QuadPart), frame, pos.x, pos.y, pos.z, rc.x, rc.y, rc.z, rr.x, rr.y, rr.z, pp.x, pp.y,
         pp.z, sx, sy, on ? 1 : 0);
    if (!f.ref_shot && t > 1.2) f.ref_shot = true, logf("ZDRSPAWN SHOT followref");  // still camera grab
    if (!f.shot && t > kStill + (s.v[3] - kStill) / 2) f.shot = true, logf("ZDRSPAWN SHOT follow");  // mid-motion grab
    if (!on) return void(++f.offscreen);
    if (f.n < kMaxSamples) g_samples[f.n][0] = sx, g_samples[f.n][1] = sy, f.n_ref += t < kStill, ++f.n;
}

void tp_tick(ULONGLONG now) {
    const Step& s = g.s[g.si];
    const vise::Vec3 to{s.v[0], s.v[1], s.v[2]};
    vise::NativeCall rq;
    rq.push_vec3(to);
    if (!CALL(REQUEST_COLLISION_AT_COORD, rq)) return;
    if (!g.moved) {  // collision at the target first, as vise-menu's teleport, so the player does not fall through
        vise::NativeCall c, l;
        c.push_vec3(to);
        if (!CALL(HAS_COLLISION_LOADED_AROUND_POSITION, c) || !CALL(IS_LOAD_SCENE_LOADED, l)) return;
        g.ok_n = c.return_bool(0) ? g.ok_n + 1 : 0;
        const ULONGLONG el = now - g.t0;
        if ((g.ok_n < 3 || !(l.return_bool(0) || el > 10000)) && el < 20000) return;
        if (g.ok_n < 3) step_fail("tp: collision at the target not loaded after 20000 ms (moved anyway)");
        vise::NativeCall hh, st;
        hh.push_handle(g.ped), hh.push_f32(s.v[3]);
        if (!set_coords(g.ped, to) || !CALL(SET_ENTITY_HEADING, hh) || !CALL(LOAD_SCENE_STOP, st)) return;
        logf("ZDRSPAWN TP moved after %llu ms collision=%d scene=%d", static_cast<unsigned long long>(el),
             g.ok_n >= 3, l.return_bool(0) ? 1 : 0);
        g.moved = true, g.moved_at = now, g.ok_n = 0;
        return;
    }
    bool col = false;
    if (!ent_bool(HAS_COLLISION_LOADED_AROUND_ENTITY, "HAS_COLLISION_LOADED_AROUND_ENTITY", g.ped, col)) return;
    g.ok_n = col ? g.ok_n + 1 : 0;
    if ((g.ok_n < 30 || now - g.moved_at < 2000) && now - g.moved_at < 15000) return;
    vise::Vec3 at{};
    if (!coords(g.ped, at)) return;
    logf("ZDRSPAWN TP settled at %.2f %.2f %.2f (asked z %.2f) collision_around=%d after %llu ms", at.x, at.y, at.z,
         to.z, col ? 1 : 0, static_cast<unsigned long long>(now - g.moved_at));
    if (!col) step_fail("tp: no collision around the player 15000 ms after the move");
    next_step();
}

// The current step: create its models first (check..task), then act.
void step(ULONGLONG now) {
    if (g.si >= g.ns) return finish();
    const Step& s = g.s[g.si];
    if (s.count && !g.phase) return void((g.phase = true, g.cur = s.first, g.st = St::check));
    switch (s.op) {
    case Op::spawn:
        break;
    case Op::at:
        g.abs = true, g.anchor = {s.v[0], s.v[1], s.v[2]}, g.anchor_h = s.v[3];
        if (s.v[4]) {  // z = first surface below the given point (deck, jetty, ground)
            Out gz{}, nrm{};
            vise::NativeCall c;
            c.push_vec3(g.anchor), c.push_u64(reinterpret_cast<uintptr_t>(&gz)), c.push_u64(reinterpret_cast<uintptr_t>(&nrm));
            if (!CALL(GET_GROUND_Z_AND_NORMAL_FOR_3D_COORD, c)) return;
            const bool hit = c.return_bool(0) && std::isfinite(gz.x) && gz.x < s.v[2] && gz.x > s.v[2] - 50;
            logf("ZDRSPAWN AT ground hit=%d z=%.3f (out %.3f %.3f %.3f normal %.2f %.2f %.2f) below %.2f", c.return_bool(0) ? 1 : 0,
                 gz.x, gz.x, gz.y, gz.z, nrm.x, nrm.y, nrm.z, s.v[2]);
            if (hit) g.anchor.z = gz.x;
            else step_fail("at: no ground below the point (kept its z)");
        }
        logf("ZDRSPAWN AT %.2f %.2f %.2f heading=%.1f deg", g.anchor.x, g.anchor.y, g.anchor.z, s.v[3] * 180 / kPi);
        break;
    case Op::freeze:
        g.freeze = s.v[0] != 0;
        logf("ZDRSPAWN FREEZE %d", g.freeze ? 1 : 0);
        break;
    case Op::tp: {
        vise::NativeCall l, rq;
        l.push_vec3({s.v[0], s.v[1], s.v[2]}), l.push_f32(60), l.push_i32(0);
        rq.push_vec3({s.v[0], s.v[1], s.v[2]});
        if (!CALL(REQUEST_COLLISION_AT_COORD, rq) || !CALL(LOAD_SCENE_START_SPHERE, l)) return;
        logf("ZDRSPAWN TP to %.2f %.2f %.2f heading=%.1f deg", s.v[0], s.v[1], s.v[2], s.v[3] * 180 / kPi);
        g.t0 = now, g.moved = false, g.ok_n = 0, g.st = St::tp;
        return;
    }
    case Op::spin:
        spin_start(s);
        break;
    case Op::follow:
        return follow_start(s);
    case Op::collide:
        collide(s);
        break;
    case Op::wait:
        logf("ZDRSPAWN WAIT %.1f s", s.v[0]);
        g.hold_until = now + static_cast<ULONGLONG>(s.v[0] * 1000), g.st = St::hold;
        return;
    case Op::shot:  // held so a grab polled every 0.5 s lands while the scene is still set
        logf("ZDRSPAWN SHOT %s", s.tag);
        g.hold_until = now + kShotHoldMs, g.st = St::hold;
        return;
    case Op::where:
        where();
        break;
    case Op::cam: {  // a still scripted camera, as follow_start makes one, left on to the end of the run
        vise::NativeCall c, rc;
        c.push_u32(kScriptedCamera), c.push_vec3({s.v[0], s.v[1], s.v[2]}), c.push_vec3({s.v[3], 0, s.v[4]});
        c.push_f32(60), c.push_bool(true), c.push_i32(2);
        rc.push_bool(true), rc.push_bool(false), rc.push_i32(0), rc.push_bool(true), rc.push_bool(false), rc.push_i32(0);
        if (!CALL(CREATE_CAMERA_WITH_PARAMS, c)) return;
        if (c.return_i32(0) < 0) {
            step_fail("cam: CREATE_CAMERA_WITH_PARAMS gave no camera");
            break;
        }
        vise::NativeCall ac;
        ac.push_i32(c.return_i32(0)), ac.push_bool(true);
        if (!CALL(SET_CAM_ACTIVE, ac) || !CALL(RENDER_SCRIPT_CAMS, rc)) return;
        g.still_cam = c.return_i32(0);
        logf("ZDRSPAWN CAM director render state %d (1 = on)", script_cams(true));
        logf("ZDRSPAWN CAM %d at %.2f %.2f %.2f pitch=%.1f heading=%.1f deg", c.return_i32(0), s.v[0], s.v[1], s.v[2],
             s.v[3] * 180 / kPi, s.v[4] * 180 / kPi);
        break;
    }
    }
    if (g.st != St::done) next_step();
}

void tick() {
    const ULONGLONG now = GetTickCount64();
    if (g.st != St::wait) spin_tick();
    if (g.still_cam >= 0 && g.st != St::follow) script_cams(true);
    switch (g.st) {
    case St::wait: {
        if (!vise::Host(g.host).has_natives()) return;  // not live yet; keep waiting
        bool ok = false;
        if (!player_in_world(ok)) return;
        if (!ok) return void(g.ready_since = 0);
        if (!g.ready_since) g.ready_since = now;
        if (now - g.ready_since < kSettleMs) return;
        logf("ZDRSPAWN begin %d models %d steps", g.nm, g.ns);
        g.base = find_image();
        if (!g.base) return fail("no 1.0.2.1 game image in the process");
        if (!sig_at(g.base + kRvaTaskPin, kPinSig, sizeof(kPinSig)) ||
            !sig_at(g.base + kRvaTaskUnpin, kUnpinSig, sizeof(kUnpinSig)))
            return fail("task pin/unpin signature mismatch");
        g.si = 0, g.phase = false, g.st = St::step;
        return;
    }
    case St::step:
        return step(now);
    case St::hold:
        if (now >= g.hold_until) next_step();
        return;
    case St::tp:
        return tp_tick(now);
    case St::follow:
        return follow_tick();
    case St::check: {
        const Model& m = g.m[g.cur];
        g.key = m.key;
        bool valid = false, cd = false;
        if (!model_bool(IS_MODEL_VALID, "IS_MODEL_VALID", valid) ||
            !model_bool(IS_MODEL_IN_CDIMAGE, "IS_MODEL_IN_CDIMAGE", cd))
            return;
        logf("ZDRSPAWN [%d %s] key=%016llX valid=%d in_cdimage=%d", g.cur, m.name, static_cast<unsigned long long>(m.key),
             valid ? 1 : 0, cd ? 1 : 0);
        g.t0 = now, g.next_request = 0, g.st = St::load;
        return;
    }
    case St::load: {
        if (now - g.t0 > kLoadTimeoutMs) return model_fail("not loaded after 20000 ms");
        if (now >= g.next_request) {
            g.next_request = now + 500;
            vise::NativeCall c;
            c.push_u64(g.key);
            if (!CALL(REQUEST_MODEL, c)) return;
        }
        bool loaded = false;
        if (!model_bool(HAS_MODEL_LOADED, "HAS_MODEL_LOADED", loaded) || !loaded) return;
        logf("ZDRSPAWN [%d %s] loaded after %llu ms", g.cur, g.m[g.cur].name, static_cast<unsigned long long>(now - g.t0));
        g.retries = 0, g.st = St::submit;
        return;
    }
    case St::submit: {
        // The anchor: 1.5 m in front of the player at chest height (ped origin near the hips), facing the player, or
        // the `at` point and heading. Spawn blocks lie side by side 1.5 m apart, centred on the facing line, plus the
        // per-line offset. GTA forward for heading h = (-sin h, cos h), right = (cos h, sin h).
        const Step& s = g.s[g.m[g.cur].step];
        vise::Vec3 at = g.anchor;
        float hd = g.anchor_h, fwd0 = 0, up0 = 0;
        if (!g.abs) {
            vise::NativeCall h;
            h.push_handle(g.ped);
            if (!coords(g.ped, at) || !CALL(GET_ENTITY_HEADING, h)) return;
            hd = h.return_f32(0), fwd0 = 1.5f, up0 = 0.3f;
        }
        if (!finite(at) || !std::isfinite(hd)) return fail("anchor coords or heading not finite");
        const bool block = s.op == Op::spawn;
        const float* o = g.m[g.cur].off;
        const float side = ((block ? static_cast<float>(g.cur - s.first) : 0) -
                            (block ? static_cast<float>(s.count - 1) / 2 : 0)) * 1.5f + o[0],
                    fwd = fwd0 + o[1];
        const vise::Vec3 pos{at.x - std::sin(hd) * fwd + std::cos(hd) * side,
                             at.y + std::cos(hd) * fwd + std::sin(hd) * side, at.z + up0 + o[2]};
        g.face = g.abs ? hd : hd + kPi;  // object's forward toward the player
        if (g.face > kPi) g.face -= 2 * kPi;
        int32_t slot = -1;
        const char* why = "";
        const uint32_t token = object_token(slot, why);
        if (!token) return void(++g.retries >= 300 ? fail(why) : void());  // scanning / no program: transient
        // 11 cells {model, v3 (2), 0 net, 1 host, 0 unread, dynamic 0, force_object 0, flags 0, owner ptr 0, token}.
        // Cell 9 is a pointer the game dereferences when non-zero: one cell short put the token there (2026-12-10 fault).
        vise::NativeCall c;
        c.push_u64(g.key);
        c.push_vec3(pos);
        for (int i = 0; i < 7; ++i) c.push_u64(i == 1 ? 1 : 0);
        c.push_u64(token);
        if (c.ctx.arg_count != 11) return fail("CREATE_OBJECT_NO_OFFSET needs 11 cells");
        const uint64_t* a = c.ctx.args;
        logf("ZDRSPAWN cells n=%u %llX %llX %llX %llX %llX %llX %llX %llX %llX %llX %llX", c.ctx.arg_count, a[0], a[1],
             a[2], a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10]);
        if (!CALL(CREATE_OBJECT_NO_OFFSET, c)) return;
        const uintptr_t task = static_cast<uintptr_t>(c.return_u64(0));
        if (task < 0x10000u || !readable(task, 0x40)) return model_fail("bad task pointer from CREATE_OBJECT_NO_OFFSET");
        if (!seh_pin(task)) return fail("task pin faulted");
        g.strong = static_cast<uint32_t>(g.holder[0]);
        if (!g.strong) return fail("task pin gave no strong handle");
        g.tls_slot = slot, g.frames = 0, g.st = St::task;
        logf("ZDRSPAWN [%d %s] submitted token=%u slot=%d task=0x%llX", g.cur, g.m[g.cur].name, token, slot,
             static_cast<unsigned long long>(task));
        return;
    }
    case St::task: {
        const uintptr_t a = resolve_strong(g.tls_slot, g.strong);
        uint64_t q[8] = {};
        if (a >= 0x10000u && rd(a, q, sizeof(q)) && ((q[2] >> 16) & 0xFFu) >= 5u) {  // finished: only now unpin
            const uint32_t status = static_cast<uint32_t>((q[2] >> 16) & 0xFFu);
            const uint64_t err = q[4];
            g.obj = {q[5], q[6]};
            if (!seh_unpin()) return fail("task unpin faulted");
            if (status != 5u || err != 0 || !g.obj.valid()) {
                char b[96];
                std::snprintf(b, sizeof(b), "create task status %u error 0x%llX", status,
                              static_cast<unsigned long long>(err));
                return model_fail(b);
            }
            bool exists = false;
            if (!ent_bool(DOES_ENTITY_EXIST, "DOES_ENTITY_EXIST", g.obj, exists)) return;
            if (!exists) return model_fail("DOES_ENTITY_EXIST false right after the task");
            // Frozen per `freeze` (default on); follow props always (moved by script; spin unfreezes its props).
            const bool frz = g.freeze || g.s[g.m[g.cur].step].op == Op::follow;
            vise::NativeCall m, hh, r;
            m.push_handle(g.obj), m.push_bool(true), m.push_bool(true);
            hh.push_handle(g.obj), hh.push_f32(g.face);
            r.push_u64(g.key);
            if (!CALL(SET_ENTITY_AS_MISSION_ENTITY, m) || !freeze(g.obj, frz) || !CALL(SET_ENTITY_HEADING, hh) ||
                !CALL(SET_MODEL_AS_NO_LONGER_NEEDED, r))
                return;
            vise::Vec3 at{};
            if (!coords(g.obj, at)) return;
            logf("ZDRSPAWN [%d %s] created handle=%016llX:%016llX at %.2f %.2f %.2f frozen=%d", g.cur, g.m[g.cur].name,
                 static_cast<unsigned long long>(g.obj.hi), static_cast<unsigned long long>(g.obj.lo), at.x, at.y, at.z,
                 frz ? 1 : 0);
            g.m[g.cur].created = true, g.m[g.cur].obj = g.obj, ++g.created;
            return next_model();
        }
        // Never unpin a running task (corrupts the script heap): leave it pinned, and stop (the pin holder is shared).
        if (++g.frames >= 300) return fail("create task still running after 300 ticks (left pinned)");
        return;
    }
    case St::alive: {
        if (now < g.next_alive) return;
        g.next_alive += 1000;
        int live = 0;
        for (int i = 0; i < g.nm; ++i) {
            bool exists = false;
            if (g.m[i].created && !ent_bool(DOES_ENTITY_EXIST, "DOES_ENTITY_EXIST", g.m[i].obj, exists)) return;
            live += exists;
        }
        logf("ZDRSPAWN alive %d exists=%d/%d", ++g.alive_n, live, g.created);
        if (g.alive_n < static_cast<int>(kAliveSeconds)) return;
        return end_run();
    }
    case St::done:
        return;
    }
}

void VISE_CALL on_tick(void*, double) { tick(); }

// ---- zdr-spawn.txt ------------------------------------------------------------------------------------------------
// Path of a file beside this .asi.
bool beside(const char* file, char* path) {
    HMODULE self = nullptr;
    if (!GetModuleHandleExA(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                            reinterpret_cast<LPCSTR>(&beside), &self))
        return false;
    const DWORD n = GetModuleFileNameA(self, path, MAX_PATH);
    char* slash = n && n < MAX_PATH ? std::strrchr(path, '\\') : nullptr;
    if (!slash || static_cast<size_t>(slash - path) + 2 + std::strlen(file) > MAX_PATH) return false;
    return std::snprintf(slash, MAX_PATH - (slash - path), "\\%s", file), true;
}
bool name_ok(const char* s, size_t len) {
    bool ok = len && len < sizeof(Model::name);
    for (size_t i = 0; ok && i < len; ++i) {
        const char c = s[i];
        ok = (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == '_' || c == '.' ||
             c == '-' || c == '/' || c == '\\';
    }
    return ok;
}
// Hubs: "<file>.json" beside the plugin ({"hubs": {...}}: per hub its "game" x,y,z then "spin" cw or ccw, as in
// selftest.cpp), or inline "x,y,z[,d];x,y,z[,d];..." with d = 1 ccw (default) or -1 cw seen from above. Exactly four.
bool parse_hubs(const char* tok, float hub[4][4]) {
    const size_t n = std::strlen(tok);
    if (n > 5 && !std::strcmp(tok + n - 5, ".json")) {
        char path[MAX_PATH], buf[8192] = {};
        FILE* f = beside(tok, path) && name_ok(tok, n) ? std::fopen(path, "rb") : nullptr;
        if (!f) return false;
        std::fread(buf, 1, sizeof(buf) - 1, f);
        std::fclose(f);
        const char* p = buf;
        for (int i = 0; i < 4; ++i) {
            const char* sp = (p = std::strstr(p, "\"game\"")) ? std::strstr(p, "\"spin\"") : nullptr;
            const char* v = sp ? std::strchr(sp + 6, '"') : nullptr;
            if (!v || std::sscanf(std::strchr(p, '[') + 1, "%f , %f , %f", &hub[i][0], &hub[i][1], &hub[i][2]) != 3)
                return false;
            hub[i][3] = std::strncmp(v, "\"ccw\"", 5) ? -1.0f : 1.0f;
            p = v;
        }
        return true;
    }
    const char* p = tok;
    for (int i = 0; i < 4; ++i) {
        int used = 0;
        hub[i][3] = 1;
        if (std::sscanf(p, "%f,%f,%f%n", &hub[i][0], &hub[i][1], &hub[i][2], &used) != 3) return false;
        p += used;
        if (*p == ',' && (std::sscanf(p + 1, "%f%n", &hub[i][3], &used) != 1 || (p += 1 + used, false))) return false;
        if (*p != (i < 3 ? ';' : '\0')) return false;
        ++p;
    }
    return true;
}

// zdr-spawn.txt beside this .asi, one item per line, run top to bottom; blank lines and # comments are skipped,
// a bad line is logged and skipped. Names: [A-Za-z0-9_./\-] < 64 chars. Headings in degrees. Lines:
//   name [right forward up]   model, spawned with the model lines next to it (up to 8 side by side)
//   at x y z heading [ground]  later models at this point (heading = their forward) instead of in front of the player;
//                             `ground`: z = the first surface below x y z (start z picks deck, jetty or ground)
//   tp x y z heading          move the player (z = ped origin, as `where` logs it), wait for collision and streaming
//   freeze [1|0]              later models frozen (default 1) or left to physics
//   spin body prop hubs rev/s [scale [move]]  body plus four props placed at the hubs each tick, turning about their up
//                             axis; move > 0 swings the body that many metres sideways at 0.5 Hz (hub check);
//                             prop "cw,ccw" = one blade model per spin direction (clockwise hubs get the first)
//   follow model dx dy dz seconds [orbit:radius_m:deg_s | line:m_s[:climb_deg]]  per-tick camera lock test (default
//                             camera: the gameplay camera; with a path a scripted camera that stands 2 s, then moves;
//                             line:25:90 rises straight up at 25 m/s looking level)
//   collide model             dimensions, collision, four rays through the model
//   cam x y z pitch heading   a still scripted camera there (degrees; pitch < 0 looks down), on to the end of the run
//   wait seconds | shot tag | where
// No usable line keeps the default: one donor skateboard.
void read_config() {
    char path[MAX_PATH];
    if (!beside("zdr-spawn.txt", path)) return;
    FILE* f = std::fopen(path, "rb");
    if (!f) return logf("ZDRSPAWN config %s absent, model %s", path, g.m[0].name);
    char line[256];
    int nm = 0, ns = 0;
    auto add_model = [&](const char* name, int step, const float* off = nullptr) {
        if (nm >= kMaxModels || !name_ok(name, std::strlen(name))) return false;
        Model& m = g.m[nm++];
        m = {};
        std::snprintf(m.name, sizeof(m.name), "%s", name);
        if (off) std::memcpy(m.off, off, sizeof(m.off));
        return m.step = step, true;
    };
    for (int ln = 1; std::fgets(line, sizeof(line), f); ++ln) {
        char* s = line;
        while (*s == ' ' || *s == '\t' || static_cast<uint8_t>(*s) == 0xEF || static_cast<uint8_t>(*s) == 0xBB ||
               static_cast<uint8_t>(*s) == 0xBF)
            ++s;  // spaces and a UTF-8 BOM
        s[std::strcspn(s, "\r\n")] = '\0';
        const size_t len = std::strcspn(s, " \t");
        if (!len || *s == '#') continue;
        const std::string_view w(s, len);
        const char* rest = s + len;
        Step st{};
        st.line = ln, st.first = nm;
        char a[64] = "", b[64] = "", c[192] = "", extra = 0;
        int k = 0;
        bool ok = ns < kMaxSteps;
        if (w == "at" || w == "tp") {
            st.op = w == "at" ? Op::at : Op::tp;
            k = std::sscanf(rest, "%f %f %f %f %63s %c", &st.v[0], &st.v[1], &st.v[2], &st.v[3], a, &extra);
            st.v[4] = k == 5 && st.op == Op::at && !std::strcmp(a, "ground");
            ok = ok && (k == 4 || st.v[4] == 1) && finite({st.v[0], st.v[1], st.v[2]}) && std::isfinite(st.v[3]);
            st.v[3] *= kPi / 180;
        } else if (w == "freeze") {
            st.op = Op::freeze, st.v[0] = 1;
            k = std::sscanf(rest, "%f %c", &st.v[0], &extra);
            ok = ok && (k == EOF || k == 1);
        } else if (w == "wait") {
            st.op = Op::wait;
            ok = ok && std::sscanf(rest, "%f %c", &st.v[0], &extra) == 1 && st.v[0] >= 0 && st.v[0] <= 3600;
        } else if (w == "shot") {
            st.op = Op::shot;
            ok = ok && std::sscanf(rest, " %31[A-Za-z0-9_.-] %c", st.tag, &extra) == 1;
        } else if (w == "cam") {
            st.op = Op::cam;
            ok = ok && std::sscanf(rest, "%f %f %f %f %f %c", &st.v[0], &st.v[1], &st.v[2], &st.v[3], &st.v[4], &extra) == 5 &&
                 finite({st.v[0], st.v[1], st.v[2]}) && std::isfinite(st.v[3]) && std::isfinite(st.v[4]);
            st.v[3] *= kPi / 180, st.v[4] *= kPi / 180;
        } else if (w == "where") {
            st.op = Op::where;
            ok = ok && std::sscanf(rest, " %c", &extra) == EOF;
        } else if (w == "collide") {
            st.op = Op::collide, st.count = 1;
            ok = ok && std::sscanf(rest, " %63s %c", a, &extra) == 1 && add_model(a, ns);
        } else if (w == "follow") {
            st.op = Op::follow, st.count = 1;
            k = std::sscanf(rest, " %63s %f %f %f %f %63s %c", a, &st.v[0], &st.v[1], &st.v[2], &st.v[3], b, &extra);
            if (k == 6) {
                st.path = !std::strncmp(b, "orbit:", 6) ? 'o' : !std::strncmp(b, "line:", 5) ? 'l' : '?';
                const int got = st.path == '?' ? 0 : std::sscanf(std::strchr(b, ':') + 1, "%f:%f %c", &st.p[0], &st.p[1], &extra);
                ok = ok && (st.path == 'o' ? got == 2 : st.path == 'l' && (got == 1 || got == 2));
            }
            ok = ok && (k == 5 || k == 6) && st.v[3] > kStill && st.v[3] <= 600 && add_model(a, ns);
        } else if (w == "spin") {
            st.op = Op::spin, st.count = 5, st.v[1] = 1;
            k = std::sscanf(rest, " %63s %63s %191s %f %f %f %c", a, b, c, &st.v[0], &st.v[1], &st.v[2], &extra);
            ok = ok && k >= 4 && k <= 6 && std::isfinite(st.v[0]) && std::isfinite(st.v[1]) &&
                 std::isfinite(st.v[2]) && st.v[2] >= 0 && parse_hubs(c, st.hub) &&
                 nm + 5 <= kMaxModels && add_model(a, ns);
            char* ccw = std::strchr(b, ',');  // "cw_blade,ccw_blade": each hub gets the blade of its spin direction
            if (ccw) *ccw++ = '\0';
            for (int i = 0; ok && i < 4; ++i) ok = add_model(ccw && st.hub[i][3] >= 0 ? ccw : b, ns);
        } else {  // model line: joins the spawn block just before it
            float off[3] = {};
            k = std::sscanf(rest, "%f %f %f %c", &off[0], &off[1], &off[2], &extra);
            const bool join = ns && g.s[ns - 1].op == Op::spawn && g.s[ns - 1].count < kMaxBlock;
            std::snprintf(a, sizeof(a), "%.*s", static_cast<int>(len < 63 ? len : 63), s);
            ok = (join || ok) && (k == EOF || k == 3) && finite({off[0], off[1], off[2]}) && len < sizeof(a) &&
                 add_model(a, join ? ns - 1 : ns, off);
            if (ok) {
                if (join) {
                    ++g.s[ns - 1].count;
                    continue;
                }
                st.op = Op::spawn, st.count = 1;
            }
        }
        if (!ok) {
            nm = st.first;  // drop the models this line added
            logf("ZDRSPAWN config line %d skipped (bad syntax, bad name, or more than %d models / %d steps)", ln,
                 kMaxModels, kMaxSteps);
            continue;
        }
        g.s[ns++] = st;
    }
    std::fclose(f);
    if (ns) g.nm = nm, g.ns = ns;
}

}  // namespace

VISE_PLUGIN_ENTRY(const vise_host_api_v1* host, vise_plugin_info_v1* info) {
    vise::Host api(host);
    if (const auto st = api.check(); st != VISE_OK) return st;
    if (const auto st = vise::fill_info(info, "zdr-spawn", "0.2.0", "ext-larpfpv"); st != VISE_OK) return st;
    g.host = host;
    read_config();
    for (int i = 0; i < g.nm; ++i) {
        Model& m = g.m[i];
        m.key = model_key(m.name);
        logf("ZDRSPAWN loaded plugin, model %d %s key=%016llX offset %.2f %.2f %.2f step %d", i, m.name,
             static_cast<unsigned long long>(m.key), m.off[0], m.off[1], m.off[2], m.step);
    }
    static const char* const ops[] = {"spawn", "at", "tp", "freeze", "spin", "follow", "collide", "wait", "shot", "where", "cam"};
    for (int i = 0; i < g.ns; ++i)
        logf("ZDRSPAWN config step %d line %d %s models %d..%d", i, g.s[i].line, ops[static_cast<int>(g.s[i].op)],
             g.s[i].first, g.s[i].first + g.s[i].count - 1);
    vise_handle_t tick{};
    return api.register_tick(&on_tick, nullptr, &tick);
}
