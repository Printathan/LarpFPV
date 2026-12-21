#pragma once
#ifdef _WIN32
#include <windows.h>
#endif
// Only exchange a small snapshot, never a pointer to the live flight frame.
// Matches register b1. Each uint4 holds two packed libfpv rows.
typedef struct AnalogSignal {
    unsigned count;
    float roll, boost, sweep;
    float tint[2], loss, reserved;
    unsigned char lines[320 * 8];
} AnalogSignal;
typedef struct AnalogFeed {
    unsigned height, field, wide;
    float luma, chroma, sharp;
    AnalogSignal link;
} AnalogFeed;
typedef int (*AnalogPublish)(const AnalogFeed *);
typedef AnalogPublish (*AnalogStart)(void (*log_line)(const char *, ...), int mode);
