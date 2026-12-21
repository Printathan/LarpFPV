// SPDX-License-Identifier: GPL-3.0-or-later
// A private module keeps the INAV and Betaflight C symbols in separate images.
#include "chupito.h"
#include "dynamics/dynamics.h"
#include "inav/inav.h"
#include "guidance.h"
#include <cmath>
#include <initializer_list>

namespace {
WingState state{};
Guidance guidance{};
int publish(ChupitoSample *s, float power) {
    *s = {state.vn, state.ve, state.vd, state.roll, state.pitch, state.yaw,
          state.p, state.q, state.r, state.airspeed, power, guidance.circling,
          {state.elevons[0], state.elevons[1]}};
    for (float x : {s->vn, s->ve, s->vd, s->roll, s->pitch, s->yaw, s->p, s->q, s->r, s->airspeed, power})
        if (!std::isfinite(x)) return 0;
    return state.airspeed < 150.0f;
}
int start(float heading, ChupitoSample *s) {
    try {
        guidance = {};
        inav_reset();
        return wing_launch(heading, &state) && publish(s, 0.0f);
    } catch (...) { return 0; }
}
int run(const ChupitoInput *input, ChupitoSample *s) {
    if (!input || !s) return 0;
    try {
        ChupitoInput u = *input;
        guidance.steer(u, state);
        inav_controls(u.mode == WingMode::Manual, u.rollRate, u.pitchRate, u.expo);
        float left = 0, right = 0, power = 0;
        inav_step(0.002f, u.roll, u.pitch, u.power, state.p, state.q, state.airspeed,
                  &left, &right, &power);
        return wing_step(left, right, power, u.wn, u.we, u.wd, &state) && publish(s, power);
    } catch (...) { return 0; }
}
int contact(ChupitoSample *s) {
    if (!s || !std::isfinite(s->power)) return 0;
    return wing_contact(s->vn, s->ve, s->vd, s->p, s->q, s->r, &state) && publish(s, s->power);
}
int init(const char *assets) {
    try { return wing_init(assets); } catch (...) { return 0; }
}
}
#ifdef _WIN32
#define WING_EXPORT __declspec(dllexport)
#else
#define WING_EXPORT __attribute__((visibility("default")))
#endif
extern "C" WING_EXPORT const ChupitoApi *chupito_access(unsigned abi) {
    static const ChupitoApi api{init, start, run, wing_close, contact};
    return abi == kChupitoAbi ? &api : nullptr;
}
