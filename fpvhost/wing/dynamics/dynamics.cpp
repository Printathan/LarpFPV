// SPDX-License-Identifier: GPL-3.0-or-later
#include "dynamics.h"

#include <algorithm>
#include <cmath>
#include <memory>

#include <FGFDMExec.h>
#include <initialization/FGInitialCondition.h>
#include <models/FGAuxiliary.h>
#include <models/FGPropagate.h>
#include <models/atmosphere/FGWinds.h>

namespace {
constexpr double dt = 0.002;
constexpr double metre_per_ft = 0.3048;
constexpr double rad_per_deg = 0.017453292519943295;
constexpr double launch_alpha = 3.8 * rad_per_deg;
constexpr double launch_climb = 5.0 * rad_per_deg;
constexpr double launch_fps = 16.0 / metre_per_ft;
constexpr double launch_power = 0.5;

// Estimated 30 degrees of servo arm movement to either stop. Each servo
// lags its own saturated demand and cannot exceed 400 degrees/second.
double servo(double pos, double target) {
    constexpr double limit = dt * 400.0 / 30.0;
    const double delta = (std::clamp(target, -1.0, 1.0) - pos) * (1.0 - std::exp(-dt / 0.025));
    return pos + std::clamp(delta, -limit, limit);
}

struct Wing {
    JSBSim::FGFDMExec fdm;
    SGPropertyNode* symmetric = nullptr;
    SGPropertyNode* differential = nullptr;
    SGPropertyNode* motor = nullptr;
    double left = 0, right = 0, power = 0;
    bool flying = false;

    bool load(const char* dir) {
        fdm.SetDebugLevel(0);
        fdm.Setdt(dt);
        const auto path = SGPath::fromUtf8(dir);
        if (!fdm.LoadModel(path, path, path, "chupito", false)) return false;
        const auto props = fdm.GetPropertyManager();
        symmetric = props->GetNode("chupito/symmetric");
        differential = props->GetNode("chupito/differential");
        motor = props->GetNode("chupito/motor");
        return symmetric && differential && motor;
    }

    void update_controls() {
        symmetric->setDoubleValue((right + left) * 0.5);
        differential->setDoubleValue((right - left) * 0.5);
        motor->setDoubleValue(power);
    }

    bool launch(double heading) {
        // Re-prime integration history and clear wind without reloading XML.
        fdm.ResetToInitialConditions(JSBSim::FGFDMExec::DONT_EXECUTE_RUN_IC);
        left = right = 0;
        power = launch_power;
        update_controls();
        fdm.GetIC()->ResetIC(launch_fps * std::cos(launch_alpha), 0,
                             launch_fps * std::sin(launch_alpha), 0, 0, 0,
                             launch_alpha, 0, 0, launch_alpha + launch_climb,
                             heading, 0, 0, 0, launch_climb);
        return fdm.RunIC();
    }

    bool step(float l, float r, float throttle, float wn, float we, float wd) {
        left = servo(left, l);
        right = servo(right, r);
        power += (std::clamp(throttle, 0.0f, 1.0f) - power) * (1.0 - std::exp(-dt / 0.065));
        update_controls();
        fdm.GetWinds()->SetWindNED(wn / metre_per_ft, we / metre_per_ft, wd / metre_per_ft);
        return fdm.Run();
    }

    bool read(WingState* out) const {
        const auto prop = fdm.GetPropagate();
        WingState s{};
        // At lat/lon (0,0) the local north/east axes are ECEF Z and Y.
        // Project height separately to avoid terrain drift from Earth curvature.
        s.north = prop->GetLocation(3) * metre_per_ft;
        s.east = prop->GetLocation(2) * metre_per_ft;
        s.down = -prop->GetAltitudeASL() * metre_per_ft;
        s.vn = float(prop->GetVel(1) * metre_per_ft);
        s.ve = float(prop->GetVel(2) * metre_per_ft);
        s.vd = float(prop->GetVel(3) * metre_per_ft);
        s.roll = float(prop->GetEuler(1));
        s.pitch = float(prop->GetEuler(2));
        s.yaw = float(prop->GetEuler(3));
        s.p = float(prop->GetPQR(1));
        s.q = float(prop->GetPQR(2));
        s.r = float(prop->GetPQR(3));
        s.airspeed = float(fdm.GetAuxiliary()->GetVtrueFPS() * metre_per_ft);
        s.elevons[0] = float(left);
        s.elevons[1] = float(right);
        for (double v : {s.north, s.east, s.down})
            if (!std::isfinite(v)) return false;
        for (float v : {s.vn, s.ve, s.vd, s.roll, s.pitch, s.yaw, s.p, s.q, s.r, s.airspeed, s.elevons[0], s.elevons[1]})
            if (!std::isfinite(v)) return false;
        *out = s;
        return true;
    }
};

std::unique_ptr<Wing> wing;
} // namespace

int wing_init(const char* asset_dir) {
    wing_close();
    if (!asset_dir || !asset_dir[0]) return 0;
    try {
        auto loaded = std::make_unique<Wing>();
        if (!loaded->load(asset_dir)) return 0;
        wing = std::move(loaded);
        return 1;
    } catch (...) {
        return 0;
    }
}

int wing_launch(float heading_rad, WingState* s) {
    if (!wing || !s || !std::isfinite(heading_rad)) return 0;
    wing->flying = false;
    try {
        wing->flying = wing->launch(heading_rad) && wing->read(s);
        return wing->flying;
    } catch (...) {
        return 0;
    }
}

int wing_step(float left, float right, float power,
              float wind_n, float wind_e, float wind_d, WingState* s) {
    if (!wing || !wing->flying || !s) return 0;
    for (float v : {left, right, power, wind_n, wind_e, wind_d})
        if (!std::isfinite(v)) return 0;
    try {
        if (wing->step(left, right, power, wind_n, wind_e, wind_d) && wing->read(s)) return 1;
    } catch (...) {
        // JSBSim exceptions must never cross the C ABI.
    }
    wing->flying = false;
    return 0;
}

void wing_close(void) {
    wing.reset();
}
