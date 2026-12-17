// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

// Minimal declarations for fc/settings.h on the embedded desktop target.
// No CLI, configuration registry, flash, or generated setting lookup tables.
// Profile array sizes match the constants in 9.0.1 fc/settings.yaml.
#define SETTING_CONSTANT_MAX_CONTROL_PROFILE_COUNT 3
#define SETTING_CONSTANT_MAX_BATTERY_PROFILE_COUNT 3
#define SETTING_MIN_MAX_INDEX_BYTES 2
#define SETTING_ENCODED_NAME_MAX_BYTES 1
typedef uint16_t setting_offset_t;
typedef int32_t setting_min_t;
typedef uint32_t setting_max_t;
