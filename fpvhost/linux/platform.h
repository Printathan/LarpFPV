/* SPDX-License-Identifier: GPL-3.0-or-later
 * Linux equivalents of the handful of fixed-width bridge and clock operations.
 * Use the same monotonic epoch in the PengVIn mod and the simulator host. */
#pragma once
#include <pengvin_mod.h>
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <pthread.h>
#include <stdatomic.h>
#include <strings.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#define HOST_API __attribute__((visibility("default")))
typedef int32_t LONG;
typedef int64_t LONGLONG;
typedef uint64_t ULONGLONG;
#define MemoryBarrier() __atomic_thread_fence(__ATOMIC_SEQ_CST)
#define InterlockedExchange(slot, value) __atomic_exchange_n((slot), (value), __ATOMIC_SEQ_CST)
#define InterlockedIncrement(slot) __atomic_add_fetch((slot), 1, __ATOMIC_SEQ_CST)

/* Microseconds keep count * 1000 / frequency in range even after years of uptime. */
static int64_t monotonic_us(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (int64_t)t.tv_sec * 1000000 + t.tv_nsec / 1000;
}

static uint64_t GetTickCount64(void) {
    return (uint64_t)monotonic_us() / 1000;
}

static void sleep_until_us(int64_t time_us) {
    struct timespec at = {time_us / 1000000, (time_us % 1000000) * 1000};
    while (clock_nanosleep(CLOCK_MONOTONIC, TIMER_ABSTIME, &at, NULL) == EINTR) {}
}

/* Owned by PengVIn. The SDK guarantees the table through shutdown. */
static const pengvin_host_api_t *g_host;
static pthread_t g_sim_thread, g_audio_thread;
static int g_sim_started, g_audio_started;
static atomic_bool g_stopping, g_ui_ready;
