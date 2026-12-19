// SPDX-License-Identifier: GPL-3.0-or-later
#include "inav.h"

#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <string.h>

#include "platform.h"
#ifndef SITL_BUILD
#error This simulator requires the INAV desktop test platform
#endif
typedef struct DMA_TypeDef DMA_TypeDef; // opaque declaration for drivers/dma.h
#define USE_PITOT
#define USE_D_BOOST
#include "config/parameter_group.h"

// The embedded target has exactly one preset. Keep INAV's native accessors
// and storage but do not register parameter groups or build CLI defaults.
#undef PG_REGISTER_PROFILE_WITH_RESET_TEMPLATE
#undef PG_REGISTER_WITH_RESET_TEMPLATE
#undef PG_REGISTER_ARRAY_WITH_RESET_FN
#undef PG_RESET_TEMPLATE
#define PG_REGISTER_PROFILE_WITH_RESET_TEMPLATE(t,n,...) t *n##_ProfileCurrent
#define PG_REGISTER_WITH_RESET_TEMPLATE(t,n,...) t n##_System
#define PG_REGISTER_ARRAY_WITH_RESET_FN(t,count,n,...) t n##_SystemArray[count]
#define PG_RESET_TEMPLATE(...)

// Compile these pinned, unmodified sources as a private translation unit.
// This also lets reset clear filter histories which are file-local in INAV.
#include "common/maths.c"
#include "common/filter.c"
#include "common/lulu.c"
#include "common/fp_pid.c"
#include "fc/rc_curves.c"
// Only the manual bit is available to this embedded target. Other flight
// modes would require the complete onboard hardware and navigation stack.
#include "fc/runtime_config.h"
#undef FLIGHT_MODE
#define FLIGHT_MODE(mask) (flightModeFlags & MANUAL_MODE & (mask))
#include "flight/pid.c"
#include "flight/servos.c"

// Both TBS profiles have the same rate-loop gains.
// In particular, fw_ff_roll is 50 in both the 8.0.1 and 9.0.1 defaults.
enum { STEP_HZ = 500, GYRO_LPF_HZ = 25, RC_DEADBAND = 2 };
static pidProfile_t profile = {
    .pidControllerType = PID_TYPE_PIFF,
    .bank_fw.pid = {
        //                P   I  D   FF
        [PID_ROLL]  = { 15,  3, 7,  50 },
        [PID_PITCH] = { 15,  5, 5,  70 },
        [PID_YAW]   = { 20,  0, 0, 100 }
    },
    .dterm_lpf_type = FILTER_PT2, .dterm_lpf_hz = 10,
    .itermWindupPointPercent = 50, .iterm_relax_cutoff = 15,
    .pidItermLimitPercent = 33,
#ifdef LARP_MOJITO_GT
    .fixedWingReferenceAirspeed = 2800,
#else
    .fixedWingReferenceAirspeed = 1500,
#endif
    .fwItermLockTimeMaxMs = 500, .fwItermLockRateLimit = 40,
    .fwItermLockEngageThreshold = 10,
    .dBoostMin = 1, .dBoostMax = 1, .dBoostMaxAtAlleceleration = 7500,
    .dBoostGyroDeltaLpfHz = 80
};
static controlConfig_t controls = {
#ifdef LARP_MOJITO_GT
    .stabilized = { .rcExpo8 = 30, .rcYawExpo8 = 30, .rates = {18, 9, 3} },
    // JSBSim supplies true airspeed. Attenuate by airspeed so a fast
    // power-off glide and a slow climb obtain the appropriate gains too.
    .throttle = { .rcMid8 = 50, .rcExpo8 = 0, .dynPID = 0, .apa_pow = 100 }
#else
    .stabilized = { .rcExpo8 = 30, .rcYawExpo8 = 30, .rates = {18, 12, 4} },
    .throttle = { .rcMid8 = 50, .rcExpo8 = 0, .dynPID = 0, .apa_pow = 0 }
#endif
};
const controlConfig_t *currentControlProfile = &controls;
systemConfig_t systemConfig_System;
mixerConfig_t currentMixerConfig = { .platformType = PLATFORM_AIRPLANE };
mixerProfile_t mixerProfiles_SystemArray[MAX_MIXER_PROFILE_COUNT] = {
    [0].ServoMixers = {
        { 1, INPUT_STABILIZED_ROLL,  -80, 0 },
        { 1, INPUT_STABILIZED_PITCH, -60, 0 },
        { 2, INPUT_STABILIZED_ROLL,  -80, 0 },
        { 2, INPUT_STABILIZED_PITCH,  60, 0 },
#ifdef LARP_MOJITO_GT
        // The inner panels use more pitch and less roll. Signs reflect
        // the same left/right servo convention used on the outer pair.
        { 3, INPUT_STABILIZED_ROLL,  -60, 0 },
        { 3, INPUT_STABILIZED_PITCH, -80, 0 },
        { 4, INPUT_STABILIZED_ROLL,  -60, 0 },
        { 4, INPUT_STABILIZED_PITCH,  80, 0 },
#endif
    }
};

// Firmware inputs supplied by the host in place of the scheduler, sensors
// and RX. This target runs the virtual airplane in rate or manual mode.
uint32_t armingFlags = ARMED, flightModeFlags = 0, stateFlags = AIRPLANE;
gyro_t gyro;
attitudeEulerAngles_t attitude;
fpVector3_t HeadVecEFFiltered; // INAV heading hold is disabled on this target.
int16_t rcCommand[4];
int mixerThrottleCommand;
bool isMixerTransitionMixing;
static int16_t channels[4];
static timeMs_t clockMs;
static float airspeedCm;
static pt1Filter_t gyroMainLpf[2];
static unsigned servoPhase;
static float heldLeft, heldRight;
static bool ready;

timeMs_t millis(void) { return clockMs; }
uint32_t getLooptime(void) { return HZ2US(STEP_HZ); }
int16_t rxGetChannelValue(unsigned channel) {
    return channel < 4 ? channels[channel] : PWM_RANGE_MIDDLE;
}
int getThrottleIdleValue(void) { return PWM_RANGE_MIN; }
uint16_t getMaxThrottle(void) { return PWM_RANGE_MAX; }
float getAirspeedEstimate(void) { return airspeedCm; }
bool pitotValidForAirspeed(void) { return airspeedCm > 0; }
bool feature(uint32_t mask) { (void)mask; return false; }
bool IS_RC_MODE_ACTIVE(boxId_e id) { (void)id; return false; }
bool isFlightAxisAngleOverrideActive(uint8_t axis) { (void)axis; return false; }
float getFlightAxisRateOverride(uint8_t axis, float rate) { (void)axis; return rate; }
int8_t navigationGetHeadingControlState(void) { return NAV_HEADING_CONTROL_NONE; }
float calculateCosTiltAngle(void) { return 1; }
float getMotorMixRange(void) { return 0; }
bool mixerIsOutputSaturated(void) { return false; }

__attribute__((externally_visible))
void inav_controls(int manual, int roll, int pitch, int expo)
{
    if (!!FLIGHT_MODE(MANUAL_MODE) != !!manual) pidResetErrorAccumulators();
    if (manual) {
        ENABLE_FLIGHT_MODE(MANUAL_MODE);
        controls.manual.rates[FD_ROLL] = constrain(roll, 10, 100);
        controls.manual.rates[FD_PITCH] = constrain(pitch, 10, 100);
        controls.manual.rcExpo8 = constrain(expo, 0, 90);
    } else {
        DISABLE_FLIGHT_MODE(MANUAL_MODE);
        controls.stabilized.rates[FD_ROLL] = constrain(roll, 3, 90);
        controls.stabilized.rates[FD_PITCH] = constrain(pitch, 3, 90);
        controls.stabilized.rcExpo8 = constrain(expo, 0, 90);
    }
}

__attribute__((externally_visible)) void inav_reset(void)
{
    flightModeFlags = 0;
#ifdef LARP_MOJITO_GT
    inav_controls(0, 18, 9, 30);
#else
    inav_controls(0, 18, 12, 30);
#endif
    clockMs = 1000; // boot complete, beyond the initial I-term lock window
    airspeedCm = 0;
    channels[ROLL] = channels[PITCH] = channels[YAW] = PWM_RANGE_MIDDLE;
    channels[THROTTLE] = PWM_RANGE_MIN;
    rcCommand[ROLL] = rcCommand[PITCH] = rcCommand[YAW] = 0;
    mixerThrottleCommand = rcCommand[THROTTLE] = PWM_RANGE_MIN;
    memset(pidState, 0, sizeof pidState);
    memset(axisPID, 0, sizeof axisPID);
    memset(&gyro, 0, sizeof gyro);
    for (int axis = ROLL; axis <= PITCH; ++axis)
        pt1FilterInit(&gyroMainLpf[axis], GYRO_LPF_HZ, 1.f / STEP_HZ);

    pidProfile_ProfileCurrent = &profile;
    generateThrottleCurve(currentControlProfile);
    pidInit();
    ready = pidInitFilters();
    schedulePidGainsUpdate();
    updatePIDCoefficients();

    // No linkage offsets on the symmetric virtual wing. Preload the
    // output filter at neutral, just like a centered servo before arming.
    *servoConfigMutable() = (servoConfig_t){
        .servoCenterPulse = PWM_RANGE_MIDDLE, .servoPwmRate = 330,
        .servo_lowpass_freq = 20
    };
    pgResetFn_servoParams(servoParamsMutable(0));
    servosInit();
    servoFilterIsSet = false;
    writeServos();
    heldLeft = heldRight = 0;
    servoPhase = 0;
}

static void readAxis(int axis, float stick, float radians)
{
    const int raw = (int)lrintf(500.f * constrainf(stick, -1.f, 1.f));
    channels[axis] = PWM_RANGE_MIDDLE + raw;
    // Use the same manual throws as fc_core.c. The firmware servo mixer
    // selects rcCommand instead of axisPID when MANUAL_MODE is set.
    const bool manual = FLIGHT_MODE(MANUAL_MODE);
    rcCommand[axis] = rcLookup(applyDeadbandRescaled(raw, RC_DEADBAND, -500, 500),
                               manual ? controls.manual.rcExpo8 : controls.stabilized.rcExpo8);
    if (manual) rcCommand[axis] = rcCommand[axis] * controls.manual.rates[axis] / 100L;
    const float dps = constrainf(RADIANS_TO_DEGREES(radians), -GYRO_SATURATION_LIMIT,
                                 GYRO_SATURATION_LIMIT);
    gyro.gyroADCf[axis] = pt1FilterApply(&gyroMainLpf[axis], dps);
}

__attribute__((externally_visible))
void inav_step(float dt, float roll_stick, float pitch_stick, float throttle,
               float roll_rate, float pitch_rate, float airspeed,
               float *left, float *right, float *power)
{
    if (!ready || dt != 1.f / STEP_HZ ||
        !isfinite(roll_stick) || !isfinite(pitch_stick) || !isfinite(throttle) ||
        !isfinite(roll_rate) || !isfinite(pitch_rate) || !isfinite(airspeed)) {
        *left = *right = *power = 0;
        return;
    }

    clockMs += HZ2MS(STEP_HZ);
    airspeedCm = METERS_TO_CENTIMETERS(constrainf(airspeed, 0.f, 200.f));
    readAxis(ROLL, roll_stick, roll_rate);
    readAxis(PITCH, -pitch_stick, -pitch_rate); // INAV pitch is positive nose-down
    const int input = (int)lrintf(1000.f * constrainf(throttle, 0.f, 1.f));
    channels[THROTTLE] = PWM_RANGE_MIN + input;
    mixerThrottleCommand = rcCommand[THROTTLE] = rcLookupThrottle(input);

    if (!FLIGHT_MODE(MANUAL_MODE)) {
        updatePIDCoefficients();
        pidController(dt);
    }
    servoMixer(dt);
    writeServos();

    // Simulate the output pulse frequency on the fixed physics clock.
    // Channel 2 uses the opposite linkage. The INAV mixer has already
    // combined and clipped roll/pitch and filtered the two outputs.
    servoPhase += servoConfig()->servoPwmRate;
    if (servoPhase >= STEP_HZ) {
        servoPhase -= STEP_HZ;
        heldLeft = (servo[1] - servoParams(1)->middle) / 500.f;
        heldRight = (servoParams(2)->middle - servo[2]) / 500.f;
#ifdef LARP_MOJITO_GT
        // Preserve independent INAV travel limits and filtering before
        // reducing the panels to two equivalent aerodynamic surfaces.
        heldLeft = .5f * (heldLeft + (servo[3] - servoParams(3)->middle) / 500.f);
        heldRight = .5f * (heldRight + (servoParams(4)->middle - servo[4]) / 500.f);
#endif
    }
    *left = heldLeft;
    *right = heldRight;
    *power = (mixerThrottleCommand - PWM_RANGE_MIN) / 1000.f;
}
