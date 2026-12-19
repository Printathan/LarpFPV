// SPDX-License-Identifier: GPL-3.0-or-later
// Closed-loop game tests with both models loaded. No input device or game.
#include <windows.h>
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include "chupito.h"

namespace {
constexpr float dt = .002f;

void check(bool ok, const char *what) {
    if (!ok) {
        std::fprintf(stderr, "Mojito GT failed at %s\n", what);
        std::exit(1);
    }
}

const ChupitoApi *load(const wchar_t *name) {
    auto dll = LoadLibraryW(name);
    auto get = dll ? reinterpret_cast<GetChupitoApi>(GetProcAddress(dll, "chupito_access")) : nullptr;
    auto api = get ? get(kChupitoAbi) : nullptr;
    check(api && !get(kChupitoAbi - 1) && api->contact && api->init("wing"), "wing module");
    return api;
}

struct Flight {
    const ChupitoApi *api;
    ChupitoInput u{};
    ChupitoSample s{};

    explicit Flight(const ChupitoApi *module, float heading = 0) : api(module) {
        check(api->launch(heading, &s) && std::abs(s.airspeed - 22.f) < .1f, "launch");
        u.height = 20.f;
        u.pitchRate = 9;
        u.power = .55f;
    }
    void step() {
        check(api->step(&u, &s), "flight step");
        u.north += dt*s.vn;
        u.east += dt*s.ve;
        u.height -= dt*s.vd;
    }
    // A simulated pilot trims the nose for level flight through the sticks.
    // No autopilot, teleport or change of velocity in the speed trials.
    void level(int seconds, float throttle) {
        u.power = throttle;
        for (int i = 0; i < seconds*500; ++i) {
            u.pitch = std::clamp(.08f*(.25f*(20.f-u.height) + s.vd) - .04f*s.q, -.5f, .5f);
            step();
        }
        check(std::abs(u.height-20.f)<1.f && std::abs(s.vd)<.25f, "level pitch trim");
    }
};

void speed(const ChupitoApi *gt) {
    Flight f(gt);
    f.level(35, .49f);
    const float cruise = 3.6f*f.s.airspeed;
    f.level(35, 1.f);
    const float top = 3.6f*f.s.airspeed;
    std::printf("Mojito GT level cruise %.1f, full power %.1f km/h\n", cruise, top);
    check(std::abs(cruise-120.f)<6 && std::abs(top-250.f)<8, "6S performance");
    f.u.mode = WingMode::Return;
    // Return at full cruise distance after slowing into a turn.
    for (int i = 0; i < 75000; ++i) {
        f.step();
        check(f.u.height>15 && std::abs(f.s.roll)<1.4f, "return from high speed");
    }
    check(f.s.circling && std::abs(std::hypot(f.u.north,f.u.east)-55)<8 &&
          std::abs(f.u.height-40)<2, "capture after high speed");
}

void orbit(const ChupitoApi *gt, int radius, bool home) {
    Flight f(gt);
    f.u.radius = radius;
    f.u.mode = home ? WingMode::Return : WingMode::Loiter;
    if (home) f.u.north = 250;
    f.u.wn = -2;
    f.u.we = 4;
    float turn = 0, maxError = 0, altError = 0;
    for (int i=0; i<60000; ++i) {
        f.step();
        check(f.u.height>10 && std::abs(f.s.roll)<1.4f, "windy turn");
        if (i<30000) continue;
        const float d = std::hypot(f.u.north, f.u.east);
        maxError = std::max(maxError, std::abs(d-radius));
        altError = std::max(altError, std::abs(f.u.height-(home ? 40.f : 20.f)));
        turn += dt*(f.u.north*f.s.ve-f.u.east*f.s.vn)/std::max(1.f, d*d);
    }
    std::printf("Mojito GT %s %d m, peak radius error %.2f m, peak height error %.2f m\n",
                home ? "RTH" : "Loiter", radius, maxError, altError);
    check(f.s.circling && turn>6.3f && maxError<7 && altError<2, "orbit");
    f.u.mode = WingMode::Manual;
    f.u.power = 0;
    f.step();
    check(!f.s.circling && f.s.power==0, "release to manual");
}

void surfaces(const ChupitoApi *gt) {
    Flight f(gt);
    f.u.mode = WingMode::Manual;
    f.u.rollRate = f.u.pitchRate = 100;
    f.u.roll = 1;
    for (int i=0; i<100; ++i) f.step();
    // 80% on the outer panel and 60% inboard, averaged after the mixer.
    check(std::abs(f.s.elevons[0]+.7f)<.01f && std::abs(f.s.elevons[1]-.7f)<.01f &&
          f.s.roll>.1f, "manual roll mix");
    f.u.roll = 0;
    f.u.pitch = 1;
    for (int i=0; i<100; ++i) f.step();
    check(std::abs(f.s.elevons[0]-.7f)<.01f && std::abs(f.s.elevons[1]-.7f)<.01f,
          "manual pitch mix");
    f.s.vn = 16;
    f.s.vd = -.4f;
    f.s.p = -.9f;
    check(gt->contact(&f.s) && std::abs(f.s.vn-16)<.01f &&
          std::abs(f.s.p+.9f)<.01f && f.s.elevons[0]>.68f, "contact continuity");
    f.step();
}
} // namespace

int main() {
    const auto *ch = load(L".\\wing\\chupito.dll");
    const auto *gt = load(L".\\wing\\mojito.dll");
    ChupitoSample initial{};
    check(ch->launch(0,&initial), "independent Chupito launch");
    surfaces(gt);
    speed(gt);
    orbit(gt,35,true);
    orbit(gt,55,false);
    orbit(gt,120,true);
    gt->close();
    ChupitoInput u{};
    check(ch->step(&u,&initial) && std::abs(initial.airspeed-16.f)<.1f, "isolated flight state");
    ch->close();
    return 0;
}
