// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#ifdef __cplusplus
extern "C" {
#endif

// One simulator, one thread. Reset before arming / restarting. When paused
// skip calls entirely. Step at 500 Hz with calibrated sticks before expo.
// Roll and pitch sticks [-1,1], body rates in rad/s, right and nose-up
// positive. Airspeed in m/s. Both elevons [-1,1], trailing edge up positive.
// Throttle and requested motor power [0,1]. Mechanical lag lives in the plant.
void inav_reset(void);
// Acro rates in tens of deg/s. Manual uses percentages of stick travel.
void inav_controls(int manual, int roll, int pitch, int expo);
void inav_step(float dt, float roll_stick, float pitch_stick, float throttle,
               float roll_rate, float pitch_rate, float airspeed,
               float *left, float *right, float *power);

#ifdef __cplusplus
}
#endif
