// SPDX-License-Identifier: GPL-3.0-or-later
// Exercise the public C ABI with no controller, game or renderer.
#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#else
#define _POSIX_C_SOURCE 200809L
#include <time.h>
#endif
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include "dynamics.h"

enum { HZ = 500, N = 60000 };
static const double deg = 57.29577951308232;
static int failures;

#define CHECK(test) do { if (!(test)) { \
    fprintf(stderr, "FAIL line %d: %s\n", __LINE__, #test); ++failures; \
} } while (0)

static WingState launch(float heading) {
    WingState s;
    if (!wing_launch(heading, &s)) {
        fputs("Launch failed\n", stderr);
        exit(2);
    }
    return s;
}

static WingState fly(int ticks, float left, float right, float power) {
    WingState s;
    for (int i = 0; i < ticks; ++i) {
        if (!wing_step(left, right, power, 0, 0, 0, &s)) {
            fprintf(stderr, "Step %d of %d failed\n", i, ticks);
            exit(3);
        }
    }
    return s;
}

static void launch_and_wind(void) {
    WingState s = launch(0);
    CHECK(fabs(s.north) + fabs(s.east) + fabs(s.down) < 1e-5);
    CHECK(fabs(s.airspeed - 16) < 1e-4 && fabs(s.pitch*deg - 8.8) < .01);
    CHECK(fabs(s.vn - 15.94) < .01 && fabs(s.ve) < .01 && fabs(s.vd + 1.39) < .01);
    CHECK(!wing_step(NAN, 0, .5f, 0, 0, 0, &s));
    CHECK(!wing_step(0, 0, .5f, 0, 0, 0, NULL));
    CHECK(!wing_launch(NAN, &s));
    s = fly(1, 0, 0, .5f);
    CHECK(fabs(s.north - 15.94/HZ) < 1e-5 && s.down < 0);
    s = launch((float)(90/deg));
    CHECK(fabs(s.yaw*deg - 90) < .01 && fabs(s.vn) < .01 && s.ve > 15.9f);
    CHECK(wing_step(0, 0, .5f, 2, 4, -1, &s));
    double tas = hypot(hypot(s.vn - 2, s.ve - 4), s.vd + 1);
    CHECK(fabs(tas - s.airspeed) < 1e-4 && s.east > .031 && s.airspeed < 13);
    printf("East launch in wind     ground %.2f m/s, air %.2f m/s\n", s.ve, s.airspeed);

    // Wind, motor speed, surfaces and derivative histories must all reset.
    launch(-1.1f);
    WingState a = fly(250, -.3f, .4f, .75f);
    fly(500, 1, -1, 1);
    launch(-1.1f);
    WingState b = fly(250, -.3f, .4f, .75f);
    CHECK(fabs(a.roll - b.roll) + fabs(a.pitch - b.pitch) + fabs(a.yaw - b.yaw) < 1e-6);
    CHECK(fabs(a.north - b.north) + fabs(a.east - b.east) + fabs(a.down - b.down) < 1e-6);
}

static void contact_feedback(void) {
    WingState s = launch(1.1f);
    for (int i = 0; i < 90; ++i)
        CHECK(wing_step(-.3f, .4f, .6f, 2, 4, -1, &s));
    WingState before = s;
    CHECK(!wing_contact(0, 0, 0, 0, 0, 0, NULL));
    CHECK(!wing_contact(NAN, 0, 0, 0, 0, 0, &s));
    CHECK(!wing_contact(0, 0, 0, 0, 0, INFINITY, &s));
    CHECK(!wing_contact(0, 500, 0, 0, 0, 0, &s));
    CHECK(!wing_contact(0, 0, 0, 0, 500, 0, &s));
    // Multiple solver substeps can finish before JSBSim advances again.
    CHECK(wing_contact(8, 14, -.1f, 2, 3, -1, &s));
    CHECK(wing_contact(7, 12, -.2f, -2, 1, .5f, &s));
    CHECK(fabs(s.vn-7) + fabs(s.ve-12) + fabs(s.vd+.2) < 1e-5);
    CHECK(fabs(s.p+2) + fabs(s.q-1) + fabs(s.r-.5) < 1e-5);
    CHECK(fabs(s.airspeed-hypot(hypot(5, 8), .8)) < 1e-5);
    CHECK(fabs(s.north-before.north) + fabs(s.east-before.east) + fabs(s.down-before.down) < 1e-7);
    CHECK(s.roll == before.roll && s.pitch == before.pitch && s.yaw == before.yaw);
    CHECK(s.elevons[0] == before.elevons[0] && s.elevons[1] == before.elevons[1]);
    CHECK(wing_step(-.3f, .4f, .6f, 2, 4, -1, &s));
    CHECK(fabs((s.north-before.north)*HZ-7) + fabs((s.east-before.east)*HZ-12) < .001);
    CHECK(fabs((s.down-before.down)*HZ+.2) < .001 && s.roll < before.roll);

    // Holding the wing against a surface for three seconds must leave no
    // launch-speed drift or pre-impact lift in the first free step.
    launch(0);
    for (int i = 0; i < 3*HZ; ++i) {
        CHECK(wing_contact(0, 0, 0, 0, 0, 0, &s));
        CHECK(s.airspeed < 1e-5);
        s = fly(1, 0, 0, 0);
        CHECK(s.vd > .015 && s.vd < .022 && fabs(s.vn) < .012);
    }
    CHECK(fabs(s.north) + fabs(s.east) + fabs(s.down) < .001);
    // A hard wingtip hit can still roll the body past vertical.
    CHECK(wing_contact(0, 0, 0, 15, 0, 0, &s));
    s = fly(70, 0, 0, 0);
    CHECK(s.roll > 1.57 && s.vd > 1);
    printf("Contact feedback       repeated skid, rest, release and %.1f deg tumble\n", s.roll*deg);
}

static void controls(void) {
    for (int sign = -1; sign <= 1; sign += 2) {
        launch(0);
        WingState early = fly(10, -.8f*sign, .8f*sign, .5f);
        WingState bank = fly(90, -.8f*sign, .8f*sign, .5f);
        CHECK(early.p*sign > 0 && fabs(early.p) < .2*fabs(bank.p));
        CHECK(bank.roll*sign > .45 && bank.p*sign > 3.5 && bank.r*sign < 0);
        launch(0);
        WingState pitch = fly(50, .6f*sign, .6f*sign, .5f);
        CHECK((pitch.pitch*deg - 8.8)*sign > 3 && pitch.q*sign > 1.5 && fabs(pitch.p) < .01);
        printf("Sign %+d                 bank %+.1f deg at 200 ms, pitch rate %+.1f deg/s at 100 ms\n",
               sign, bank.roll*deg, pitch.q*deg);
    }
    launch(0);
    WingState a = fly(125, 0, 1, 1);
    launch(0);
    WingState b = fly(125, 0, 2, 2);
    CHECK(a.roll > 0 && a.pitch > .25 && a.roll == b.roll && a.pitch == b.pitch);
}

static void envelope(void) {
    launch(0);
    WingState level = fly(60*HZ, 0, 0, .443f);
    CHECK(fabs(level.down) < 1 && fabs(level.vd) < .05 && fabs(level.airspeed - 16.33) < .25);
    CHECK(fabs(level.roll) < .01 && fabs(level.east) < .25 && level.north > 950);
    printf("Neutral cruise 60 s     %.2f m/s, height change %+.2f m\n", level.airspeed, -level.down);

    launch(0);
    WingState climb = fly(10*HZ, 0, 0, .55f);
    CHECK(climb.down < -10 && climb.vd < -1 && climb.airspeed > 15);
    printf("Power .55 at 10 s       %.2f m/s, height change %+.2f m\n", climb.airspeed, -climb.down);

    // The initial dive trades altitude for speed. Measure only after settling.
    launch(0);
    WingState dive = fly(5*HZ, -.0591f, -.0591f, 1);
    WingState fast = fly(30*HZ, -.0591f, -.0591f, 1);
    CHECK(dive.vd > 0 && dive.airspeed > 30);
    CHECK(fast.airspeed > 36 && fast.airspeed < 42 && fabs(fast.vd) < .3);
    printf("Fast trim at 35 s       %.2f m/s, vertical speed %+.2f m/s\n", fast.airspeed, -fast.vd);

    launch(0);
    WingState a = fly(40*HZ, 0, 0, 0);
    WingState b = fly(20*HZ, 0, 0, 0);
    double glide = (b.north - a.north) / (b.down - a.down);
    CHECK(glide > 7 && glide < 12 && b.vd > 1 && b.vd < 2.5 && b.airspeed > 13);
    printf("Glide at 40 to 60 s     %.2f:1, final sink %.2f m/s\n", glide, b.vd);
}

// In this wings-level, still-air pull, infer lift independently from the
// change in velocity normal to the flight path after motor cutoff.
static void stall(void) {
    WingState s = launch(0);
    double peak = 0, separated = 2;
    for (int i = 0; i < 2*HZ; ++i) {
        WingState prev = s;
        s = fly(1, .6f, .6f, 0);
        if (i < HZ/3) continue;
        double vh = hypot(prev.vn, prev.ve);
        double gamma = atan2(-prev.vd, vh);
        double alpha = (prev.pitch - gamma)*deg;
        double normal = -sin(gamma)*HZ*(hypot(s.vn, s.ve) - vh)
                      + cos(gamma)*(9.78 - HZ*(s.vd - prev.vd));
        double cl = .650*normal/(.5*1.225*.112*prev.airspeed*prev.airspeed);
        if (alpha > 12 && alpha < 15) peak = fmax(peak, cl);
        if (alpha > 18) separated = fmin(separated, cl);
    }
    CHECK(peak > .75 && separated < .8*peak && s.airspeed < 10 && s.vd > 0);
    WingState recovered = fly(2*HZ, 0, 0, 0);
    double alpha = recovered.pitch + atan2(recovered.vd, hypot(recovered.vn, recovered.ve));
    CHECK(fabs(alpha)*deg < 6 && recovered.airspeed > 14 && recovered.down > s.down);
    printf("Stall and release       CL %.2f to %.2f, speed %.2f to %.2f m/s, recovery cost %.2f m\n",
           peak, separated, s.airspeed, recovered.airspeed, recovered.down - s.down);
}

static int compare(const void* a, const void* b) {
    double x = *(const double*)a, y = *(const double*)b;
    return (x > y) - (x < y);
}

static double monotonic_us(void) {
#ifdef _WIN32
    LARGE_INTEGER hz, now;
    QueryPerformanceFrequency(&hz);
    QueryPerformanceCounter(&now);
    return now.QuadPart * 1e6 / hz.QuadPart;
#else
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return now.tv_sec * 1e6 + now.tv_nsec / 1e3;
#endif
}

static void timing(void) {
    static double us[N];
    WingState s = launch(0);
    for (int i = 0; i < N; ++i) {
        const double begin = monotonic_us();
        if (!wing_step(0, 0, .443f, 0, 0, 0, &s)) exit(3);
        us[i] = monotonic_us() - begin;
    }
    qsort(us, N, sizeof(*us), compare);
    printf("%d steps at 500 Hz  p50 %.1f, p95 %.1f, p99 %.1f, maximum %.1f us\n",
           N, us[N/2], us[N*95/100], us[N*99/100], us[N-1]);
    CHECK(us[N*99/100] < 2000);
}

#ifdef _WIN32
int wmain(int argc, wchar_t** argv) {
    char path[32768];
    if (argc != 2 || !WideCharToMultiByte(CP_UTF8, 0, argv[1], -1, path, sizeof(path), NULL, NULL))
        return 2;
#else
int main(int argc, char** argv) {
    if (argc != 2) return 2;
    const char *path = argv[1];
#endif
    WingState s;
    CHECK(!wing_init(NULL) && !wing_launch(0, &s));
    if (!wing_init(path)) return 2;
    CHECK(!wing_step(0, 0, 1, 0, 0, 0, &s));
    CHECK(!wing_contact(0, 0, 0, 0, 0, 0, &s));
    launch_and_wind();
    contact_feedback();
    controls();
    envelope();
    stall();
    timing();
    wing_close();
    wing_close();
    CHECK(!wing_launch(0, &s));
    CHECK(wing_init(path) && wing_launch(0, &s));
    wing_close();
    printf("Failures %d\n", failures);
    return failures != 0;
}
