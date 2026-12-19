// SPDX-License-Identifier: GPL-3.0-or-later
#ifndef LARPFPV_WING_DYNAMICS_H
#define LARPFPV_WING_DYNAMICS_H

#ifdef __cplusplus
extern "C" {
#endif

/* One instance, owned by the simulation thread. Right-handed NED navigation
 * and forward/right/down body coordinates. Angles in radians, rates in rad/s.
 * Positive roll is right wing down, pitch is nose up, yaw turns north to east. */
typedef struct WingState {
    double north, east, down;       /* metres relative to launch */
    float vn, ve, vd;               /* ground velocity in m/s */
    float roll, pitch, yaw;         /* 3-2-1 Euler angles */
    float p, q, r;                  /* body angular velocity */
    float airspeed;                 /* true airspeed in m/s */
    float elevons[2];               /* actual servo positions, left/right, up positive */
} WingState;

/* Nonzero on success. Load the selected module's XML from asset_dir (UTF-8) once.
 * Launch also resets an existing flight. Stepping requires a successful launch. */
int wing_init(const char* asset_dir);
int wing_launch(float heading_rad, WingState* s);
/* One 2 ms tick. Already mixed left and right elevons in [-1, 1], up positive.
 * Power in [0, 1]. Wind is the NED air-mass velocity in m/s. */
int wing_step(float left, float right, float power,
              float wind_n, float wind_e, float wind_d, WingState* s);
/* Apply the resolved ground velocity (NED m/s) and angular velocity (body
 * rad/s) at this instant. No time, attitude or actuator change. */
int wing_contact(float vn, float ve, float vd, float p, float q, float r, WingState* s);
void wing_close(void);

#ifdef __cplusplus
}
#endif
#endif
