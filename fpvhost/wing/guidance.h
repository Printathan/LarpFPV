// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once
#include "chupito.h"
#include "dynamics/dynamics.h"
#include <algorithm>
#include <cmath>

// Game-only guidance for the simulated wing. Capture a point in the live
// game world. Return to launch and loiter share the same clockwise orbit.
// Feed INAV stick demands, never teleport the wing or override its velocity.
struct Guidance {
    WingMode previous = WingMode::Acro;
    float north = 0, east = 0, height = 0;
    bool circling = false;
    static float wrap(float angle) { return std::remainder(angle, 6.28318531f); }

    void steer(ChupitoInput &u, const WingState &s) {
        const bool home = u.mode == WingMode::Return;
        const bool automatic = home || u.mode == WingMode::Loiter;
        if (u.mode != previous) {
            previous = u.mode;
            circling = false;
            north = home ? 0 : u.north;
            east = home ? 0 : u.east;
            height = home ? std::max(u.height, float(u.returnHeight)) : u.height;
        }
        if (!automatic) return;
        if (home) height = std::max(height, float(u.returnHeight));

        const float dn = north - u.north, de = east - u.east;
        const float distance = std::hypot(dn, de);
        const float radius = float(u.radius);
        const float ground = std::hypot(s.vn, s.ve);
        const float course = ground > 2.f ? std::atan2(s.ve, s.vn) : s.yaw;
        // Approach tangent to the circle. Track the ground path even when
        // wind causes the nose and the direction of travel to disagree.
        const float desired = distance > 1.f ?
            std::atan2(de,dn) - std::atan2(.65f*radius, distance-radius) : course;
        const float offset = (distance-radius)/radius;
        if (std::abs(offset) < .16f) circling = true;
        const float bankFF = std::atan2(ground*ground, 9.81f*radius) / (1.f+4.f*offset*offset);
#ifdef LARP_MOJITO_GT
        // The GT reaches 33 m/s in cruise. Slow before joining the orbit,
        // otherwise a 55 m circle would need a sustained 64 degree bank.
        const float orbitSpeed = std::clamp(std::sqrt(9.81f*radius*.95f), 19.5f, 30.5f);
        const float approach = home ? std::clamp((distance-radius-70.f)/280.f, 0.f, 1.f) : 0.f;
        const float target = orbitSpeed + (33.3f-orbitSpeed)*approach;
        const float turn = std::clamp(bankFF + 1.2f*wrap(desired-course), -1.07f, 1.07f);
        const float bank = turn * std::clamp((s.airspeed-12.f)/6.f,0.f,1.f);
        const float climb = std::clamp(.36f*(height-u.height), -4.f, 6.f);
        const float speed = std::max(16.f, s.airspeed);
        const float slow = std::max(0.f, 17.f-s.airspeed);
        // The model's lift curve gives about 3 degrees of trim at 22 m/s.
        // Reduce trim and turn compensation at high speed and roll out
        // as the wing approaches a stall.
        const float trim = 30.f/(speed*speed) - .01f;
        const float pitch = std::clamp(trim + climb/speed + .022f*(climb+s.vd)
                                       - .042f*slow, -.27f, .40f);
        u.rollRate = 18; u.pitchRate = 12; u.expo = 0;
        u.roll = std::clamp(1.12f*wrap(bank-s.roll)-.07f*s.p, -1.f, 1.f);
        u.pitch = std::clamp(1.9f*(pitch-s.pitch)-.06f*s.q + 8.2f*bank*bank/speed, -.65f, .65f);
        u.power = std::clamp(target/69.f + .03f + .025f*climb + .055f*bank*bank
                              + .036f*(target-s.airspeed), .15f, .92f);
#else
        const float turn = std::clamp(bankFF + 1.2f*wrap(desired-course), -.91f, .91f);
        const float bank = std::clamp(turn, -.91f, .91f) * std::clamp((s.airspeed-8.f)/5.f,0.f,1.f);
        const float climb = std::clamp(.36f*(height-u.height), -3.f, 4.8f);
        const float slow = std::max(0.f, 14.f-s.airspeed);
        const float pitch = std::clamp(.082f + .062f*climb + .05f*bank*bank
                                       + .027f*(climb+s.vd) - .048f*slow, -.24f, .41f);
        // The simulated roll and pitch sticks use the stock rate profile
        // without expo. Do not let pilot stick preferences retune guidance.
        u.rollRate = 18; u.pitchRate = 12; u.expo = 0;
        u.roll = std::clamp(1.12f*wrap(bank-s.roll)-.07f*s.p, -1.f, 1.f);
        u.pitch = std::clamp(1.9f*(pitch-s.pitch) - .06f*s.q + .24f*bank*bank, -.65f, .65f);
        u.power = std::clamp(.442f + .026f*climb + .065f*bank*bank + .036f*(16.f-s.airspeed), .15f, .92f);
#endif
    }
};
