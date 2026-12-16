// Reproducible aperture test. Only the game's ray intersections are synthetic.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <math.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "libfpv.h"
#include "host.inc"

_Static_assert(sizeof(WorldPlane) == 84, "host plane layout");
typedef uint32_t (*scan_fn)(WorldPlane *, const float *, const float *, const float *, float,
                            float, uint32_t, uint32_t, const float *, uint32_t);
static scan_fn scan;

#define CHECK(call) do { if ((call) != FPV_OK) { fprintf(stderr, "%s: %s\n", #call, fpv_last_error()); exit(2); } } while (0)

// axis 0 pitch, 1 roll, 2 yaw. Clear means the entire quad passes without an impact.
static int clear(fpv_drone *drone, int width_mm, int offset_mm, int axis, int degrees, int speed, int phase, int horizontal) {
    const float half = degrees * 0.00872664626f;
    float q[4] = {0, 0, 0, cosf(half)};
    q[axis] = sinf(half);
    float p[3] = {offset_mm * 0.001f, -1.4f, 10};
    float v[3] = {0, speed, 0};
    fpv_frame f = {.struct_size = sizeof(f)};
    g_plane_count = 0;
    // Reset lifts the body along local up. Correct the lateral shift when banked.
    for (int i = 0; i < 2; i++) {
        CHECK(fpv_drone_reset(drone, p, q));
        CHECK(fpv_step(0.001f));
        CHECK(fpv_drone_tick(drone, 0.001f, &f));
        p[0] += offset_mm * 0.001f - f.position[0];
        p[1] += -1.4f - f.position[1];
        if (horizontal) p[2] += 10.0f - f.position[2];
    }
    if (fabsf(f.position[0] - offset_mm * 0.001f) > .001f || fabsf(f.position[1] + 1.4f) > .001f) exit(3);
    CHECK(fpv_drone_push(drone, v, 1));
    memcpy(f.velocity, v, sizeof(v));
    int next = phase ? 30 * phase : 1000;
    for (int ms = 0; ms < 45 + 2000 / speed; ms++) {
        if (!ms || 30 * ms >= next) {
            if (ms) next += 1000;
            float hubs[12];
            for (int k = 0; k < 4; k++) memcpy(hubs + 3*k, f.motors[k].position, 3 * sizeof(float));
            g_plane_count = scan(g_planes, f.position, f.rotation, f.velocity, width_mm * .001f,
                                 f.prop_radius, f.prop_ducted, f.prop_blade_count, hubs, horizontal);
            if (g_plane_count > MAX_PLANES) exit(4);
        }
        const float before = f.velocity[1];
        CHECK(fpv_step(0.001f));
        CHECK(fpv_drone_tick(drone, 0.001f, &f));
        if (!isfinite(f.position[1]) || !isfinite(f.velocity[1])) exit(5);
        if (f.impact_count || before - f.velocity[1] > speed * .1f) return 0;
        if (f.position[1] > 0.20f) return 1;
    }
    fprintf(stderr, "Trial ended without a crossing or a collision\n");
    exit(6);
}

// The original five-inch control slots are wide enough for both whoops.
// Here each slot brackets their actual outer guards, including the off-axis
// projection and a 10 mm offset on either side of the aperture centreline.
static int whoop_slots(fpv_drone *drone, const char *name, int meteor) {
    const struct {
        const char *label;
        int offset, axis, degrees, horizontal;
        int air[2], meteor[2]; // mm, expect contact first and clearance second
    } cases[] = {
        {"wall",    0, 2,  0, 0, { 0, 160}, {  0, 160}},
        {"slit",    0, 2,  0, 0, { 5, 120}, {  5, 140}},
        {"level",   0, 2,  0, 0, {75,  85}, {100, 110}},
        {"left",  -10, 2,  0, 0, {95, 105}, {120, 130}},
        {"right",  10, 2,  0, 0, {95, 105}, {120, 130}},
        {"yaw",     0, 2, 45, 0, {95, 105}, {125, 135}},
        // The unpowered quad rotates during the approach. Unobstructed
        // 30-degree entries swept up to 99 mm and 125 mm across the wall.
        {"bank",    0, 1, 30, 0, {80, 105}, {105, 130}},
        {"pitch",   0, 0, 25, 0, {75,  85}, {100, 110}},
        // Centre height is fixed. The taller half of the profile sets the limit.
        {"height",  0, 2,  0, 1, {65,  90}, { 80, 110}},
    };
    const float flat[3] = {0, 0, -0.0001f}, normal[3] = {0, 0, -9.80665f};
    const int speeds[] = {5, 15, 30};
    int failed = 0, total = 0;
    for (unsigned j = 0; j < sizeof(cases)/sizeof(*cases); j++) {
        const int *gap = meteor ? cases[j].meteor : cases[j].air;
        int passed[2] = {0}, trials = 0;
        if (cases[j].horizontal) CHECK(fpv_world_set_gravity(flat));
        for (unsigned k = 0; k < sizeof(speeds)/sizeof(*speeds); k++) {
            for (int phase = 0; phase <= 32; phase += 4) {
                for (int wide = 0; wide <= 1; wide++) {
                    int result = clear(drone, gap[wide], cases[j].offset, cases[j].axis,
                                       cases[j].degrees, speeds[k], phase, cases[j].horizontal);
                    passed[wide] += result;
                    if (result != wide && failed++ < 3)
                        fprintf(stderr, "%s %s %d mm, %d m/s, phase %d ms: unexpected %s\n",
                                name, cases[j].label, gap[wide], speeds[k], phase, result ? "clearance" : "impact");
                }
                trials++;
            }
        }
        if (cases[j].horizontal) CHECK(fpv_world_set_gravity(normal));
        printf("%s %-6s %3d mm contacts %2d/%d, %3d mm clear %2d/%d\n", name, cases[j].label,
               gap[0], trials - passed[0], trials, gap[1], passed[1], trials);
        total += 2 * trials;
    }
    printf("%s: %d/%d\n", name, total - failed, total);
    return failed;
}

// Use the same selectPreset path as the settings window. A missing floor sample
// must not turn controller calibration into seconds of unobserved free fall.
static void step_frame(fpv_drone *drone, fpv_frame *f) {
    CHECK(fpv_step(0.001f));
    CHECK(fpv_drone_tick(drone, 0.001f, f));
}

static int switch_whoop(const char *from, const char *to, int v3, int missed, int airborne) {
    const float floor_z = 2.36f;
    const float expected_radius = !strcmp(to, "betafpv-meteor75-pro") ? 0.022479f : 0.015494f;
    fpv_sim_set_options(FPV_SIM_NO_DAMAGE | FPV_SIM_NO_BATTERY_DRAIN |
                        (v3 ? FPV_SIM_PHYSICS_V3 | FPV_SIM_GRAVITY_BOOST_1_3 : 0));
    fpv_drone_desc desc;
    fpv_drone_desc_defaults(&desc);
    desc.preset = from;
    desc.position[0] = 1500;
    desc.position[1] = -860;
    desc.position[2] = floor_z + g_surface_margin + (airborne ? 4.0f : 0);
    g_plane_count = !airborne;
    g_planes[0] = (WorldPlane){.point = {1500, -860, floor_z}, .normal = {0, 0, 1}, .radius = 8};
    fpv_drone *drone = NULL;
    CHECK(fpv_drone_create(&desc, &drone));
    fpv_frame f = {.struct_size = sizeof(f)};
    if (airborne) {
        const float v[3] = {2, 0, 0};
        CHECK(fpv_drone_push(drone, v, 1));
    }
    for (int i = 0; i < (airborne ? 20 : 200); i++) step_frame(drone, &f);
    int ok = !!(f.flags & FPV_DRONE_ON_GROUND) == !airborne;
    if (missed) {
        g_plane_count = 0;
        step_frame(drone, &f);
    }
    const double time = f.sim_time;
    const float x = f.position[0], z = f.position[2], vx = f.velocity[0];
    CHECK(fpv_drone_set_preset(drone, to));
    g_plane_count = !airborne;
    step_frame(drone, &f);
    const double elapsed = f.sim_time - time;
    const float dz = f.position[2] - z;
    // The changed landing height accounts for 5 mm. No extra simulated time,
    // horizontal teleport, or reset of a moving body's velocity is allowed.
    ok &= elapsed > 0 && elapsed < 0.002 && fabsf(dz) < 0.010f &&
          fabsf(f.position[0] - x) < 0.005f && fabsf(f.velocity[0] - vx) < 0.05f &&
          fabsf(f.prop_radius - expected_radius) < 0.0002f;
    for (int i = 0; i < 150; i++) step_frame(drone, &f);
    if (airborne)
        ok &= f.position[0] > x + 0.20f && f.position[2] < z - 0.05f && f.position[2] > z - 0.5f;
    else
        ok &= (f.flags & FPV_DRONE_ON_GROUND) && fabsf(f.position[2] - z) < 0.010f &&
              fabsf(f.position[0] - x) < 0.005f && fabsf(f.velocity[2]) < 0.01f;
    if (!ok) fprintf(stderr, "%s -> %s (v3=%d missed=%d airborne=%d) dt=%.4f dz=%.3f final z=%.3f\n",
                     from, to, v3, missed, airborne, elapsed, dz, f.position[2]);
    CHECK(fpv_drone_delete(drone));
    return !ok;
}


int main(int argc, char **argv) {
    const int whoops = argc == 2 && !strcmp(argv[1], "--whoops");
    if (argc != 1 && !whoops) return 2;
    HMODULE lib = LoadLibraryA(".\\scan.dll");
    if (!lib) return 2;
    union { FARPROC raw; scan_fn fn; } proc = {.raw = GetProcAddress(lib, "game_scan")};
    if (!(scan = proc.fn)) return 2;
    fpv_global_config cfg;
    fpv_global_config_defaults(&cfg);
    cfg.data_dir = "session";
    cfg.coords.right = FPV_AXIS_POS_X;
    cfg.coords.up = FPV_AXIS_POS_Z;
    cfg.coords.forward = FPV_AXIS_POS_Y;
    cfg.coords.units_per_meter = 1;
    cfg.timing = FPV_TIMING_MANUAL;
    cfg.sim_rate_hz = 1000;
    cfg.flags = FPV_INIT_NO_DEVICE_INPUT | FPV_INIT_NO_CONFIGURATOR | FPV_INIT_NO_AUTO_PAUSE | FPV_INIT_NO_LENS_DISTORTION;
    cfg.flags |= FPV_INIT_NO_PLAYBACK;
    cfg.log_level = FPV_LOG_ERROR;
    CHECK(fpv_global_init(&cfg));
    fpv_sim_set_options(FPV_SIM_NO_DAMAGE | FPV_SIM_NO_BATTERY_DRAIN);
    float rc[FPV_CHANNEL_COUNT] = {0};
    rc[2] = -1;
    for (int i = 4; i < FPV_CHANNEL_COUNT; i++) rc[i] = -1;
    fpv_input_set_channels(rc, FPV_CHANNEL_COUNT);
    g_have_world = 1;
    fpv_world_set_raycast_callback_ex(raycast_ex, NULL);

    const char *presets[] = {"freestyler-5", "270Supra", "propeater-5", "betafpv-air65-ii", "betafpv-meteor75-pro"};
    // Centreline, off-centre, diagonal, banked, nose down. Each pair brackets the expected span.
    const struct { int offset, axis, degrees, narrow, wide; } cases[] = {
        {0, 2, 0, 0, 500}, {0, 2, 0, 250, 340}, {0, 2, 0, 285, 290}, {-50, 2, 0, 380, 400},
        {0, 2, 45, 345, 365}, {0, 1, 30, 245, 270}, {0, 1, 60, 140, 180}, {0, 0, -40, 275, 310}
    };
    const int speeds[] = {5, 15, 30};
    int failed = 0;
    for (unsigned i = whoops ? 3 : 0; i < sizeof(presets)/sizeof(*presets); i++) {
        fpv_drone_desc desc;
        fpv_drone_desc_defaults(&desc);
        desc.preset = presets[i];
        fpv_drone *drone = NULL;
        g_plane_count = 0;
        CHECK(fpv_drone_create(&desc, &drone));
        /* The host must reject playback before attempting to open a recording. */
        if (fpv_replay_play(NULL) != FPV_ERROR_BUSY || fpv_replay_ghost(NULL) != FPV_ERROR_BUSY) {
            fprintf(stderr, "Live flight accepted a playback request\n");
            return 1;
        }
        if (whoops) {
            failed += whoop_slots(drone, presets[i], i == 4);
            CHECK(fpv_drone_delete(drone));
            continue;
        }
        int trials = 0, bad = 0;
        for (unsigned j = 0; j < sizeof(cases)/sizeof(*cases); j++) {
            for (unsigned k = 0; k < sizeof(speeds)/sizeof(*speeds); k++) {
                for (int phase = 0; phase <= 32; phase += 4) {
                    for (int wide = 0; wide <= 1; wide++) {
                        int width = wide ? cases[j].wide : cases[j].narrow;
                        int expected = wide || (i >= 3 && width > 0);
                        int result = clear(drone, width, cases[j].offset, cases[j].axis, cases[j].degrees, speeds[k], phase, 0);
                        if (result != expected && bad++ < 5)
                            fprintf(stderr, "%s case %u width %d mm, %d m/s, phase %d ms: unexpected %s\n",
                                    presets[i], j, width, speeds[k], phase, result ? "clearance" : "impact");
                        trials++;
                    }
                }
            }
        }
        if (i < 3) {
            // Minimise vertical drift to isolate a level pass through a low slot.
            const float flat[3] = {0, 0, -0.0001f}, normal[3] = {0, 0, -9.80665f};
            CHECK(fpv_world_set_gravity(flat));
            for (unsigned k = 0; k < sizeof(speeds)/sizeof(*speeds); k++) {
                for (int phase = 0; phase <= 32; phase += 4) {
                    for (int wide = 0; wide <= 1; wide++) {
                        int h = wide ? 130 : 60;
                        int result = clear(drone, h, 0, 0, 0, speeds[k], phase, 1);
                        if (result != wide && bad++ < 5)
                            fprintf(stderr, "%s height %d mm, %d m/s, phase %d ms: unexpected %s\n",
                                    presets[i], h, speeds[k], phase, result ? "clearance" : "impact");
                        trials++;
                    }
                }
            }
            CHECK(fpv_world_set_gravity(normal));
        }
        printf("%s: %d/%d\n", presets[i], trials - bad, trials);
        failed += bad;
        CHECK(fpv_drone_delete(drone));
    }
    if (whoops) {
        int bad = 0;
        for (int v3 = 0; v3 < 2; v3++) {
            for (int i = 3; i <= 4; i++) {
                const char *other = presets[i == 3 ? 4 : 3];
                bad += switch_whoop(presets[i], other, v3, 0, 0);
                bad += switch_whoop(presets[i], other, v3, 1, 0);
                bad += switch_whoop(presets[i], other, v3, 0, 1);
            }
        }
        printf("Whoop preset switches: %d/12\n", 12 - bad);
        failed += bad;
    }
    fpv_global_terminate();
    FreeLibrary(lib);
    return failed != 0;
}
