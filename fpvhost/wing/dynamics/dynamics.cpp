// SPDX-License-Identifier: GPL-3.0-or-later
#include "dynamics.h"

#include <algorithm>
#include <cmath>
#include <memory>
#include <string>

#include <FGFDMExec.h>
#include <initialization/FGInitialCondition.h>
#include <models/FGAccelerations.h>
#include <models/FGAuxiliary.h>
#include <models/FGPropagate.h>
#include <models/atmosphere/FGWinds.h>

namespace {
constexpr double dt = 0.002;
constexpr double metre_per_ft = 0.3048;
constexpr double rad_per_deg = 0.017453292519943295;
#ifdef LARP_MOJITO_GT
constexpr char aircraft[] = "mojito";
constexpr double launch_alpha = 3.1 * rad_per_deg;
constexpr double launch_fps = 22.0 / metre_per_ft;
#else
constexpr char aircraft[] = "chupito";
constexpr double launch_alpha = 3.8 * rad_per_deg;
constexpr double launch_fps = 16.0 / metre_per_ft;
#endif
constexpr double launch_climb = 5.0 * rad_per_deg;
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
        if (!fdm.LoadModel(path, path, path, aircraft, false)) return false;
        const auto props = fdm.GetPropertyManager();
        // A swapped XML must fail even if the filename is correct.
        const std::string prefix = std::string(aircraft) + "/";
        symmetric = props->GetNode(prefix + "symmetric");
        differential = props->GetNode(prefix + "differential");
        motor = props->GetNode(prefix + "motor");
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

    bool contact(const JSBSim::FGColumnVector3& ned, const JSBSim::FGColumnVector3& rates) {
        // JSBSim integrates inertial velocity and rotation. Convert the
        // collision solver's Earth-relative velocities, including Earth spin.
        const auto prop = fdm.GetPropagate();
        const auto& omega = prop->in.vOmegaPlanet;
        prop->SetInertialVelocity(prop->GetTl2i() * ned + omega * prop->GetInertialPosition());
        prop->SetInertialRates(prop->GetTb2i() * rates + omega);

        // Re-evaluate airspeed and forces at the instant of impact. The
        // propagator runs before accelerations, so copy the fresh derivatives
        // back before seeding the multistep history on the new trajectory.
        fdm.SuspendIntegration();
        bool ok;
        try {
            ok = fdm.Run();
        } catch (...) {
            fdm.ResumeIntegration();
            throw;
        }
        fdm.ResumeIntegration();
        if (!ok) return false;
        const auto accel = fdm.GetAccelerations();
        prop->in.vUVWidot = accel->GetUVWidot();
        prop->in.vPQRidot = accel->GetPQRidot();
        prop->InitializeDerivatives();
        return true;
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

int wing_contact(float vn, float ve, float vd, float p, float q, float r, WingState* s) {
    if (!wing || !wing->flying || !s) return 0;
    for (float v : {vn, ve, vd, p, q, r})
        if (!std::isfinite(v)) return 0;
    try {
        const JSBSim::FGColumnVector3 ned(vn / metre_per_ft, ve / metre_per_ft, vd / metre_per_ft);
        const JSBSim::FGColumnVector3 rates(p, q, r);
        const auto air = ned - wing->fdm.GetWinds()->GetTotalWindNED();
        if (ned.Magnitude()*metre_per_ft >= 200 || rates.Magnitude() > 150 ||
            air.Magnitude()*metre_per_ft >= 150) return 0;
        if (wing->contact(ned, rates) && wing->read(s)) return 1;
    } catch (...) {
        // Keep a failed integration out of the next step.
    }
    wing->flying = false;
    return 0;
}

void wing_close(void) {
    wing.reset();
}
