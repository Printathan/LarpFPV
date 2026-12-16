/* Shot hits on the drone, pure C (no Windows headers) so shotdown_test.c can check it natively. */
#ifndef SHOTDOWN_H
#define SHOTDOWN_H
#include <math.h>
#include <stdint.h>

/* Hits between two looks at the mod's kick_seq, which goes up by 2 per hit. Unsigned, so a wrap of
 * the counter is defined. */
static inline uint32_t kick_hits(uint32_t seq, uint32_t seen) { return (seq - seen) / 2u; }

/* The times of the latest hits. A power of two, so n % SHOT_RING stays right across n's wrap. */
#define SHOT_RING 16
typedef struct {
    double t[SHOT_RING];
    uint32_t n; /* hits recorded */
} ShotRing;

/* Never-hit slots read as long ago, so a ring with fewer hits than asked (or one whose n wrapped)
 * needs no special case. */
static inline void shot_ring_clear(ShotRing *r) {
    for (int i = 0; i < SHOT_RING; i++) r->t[i] = -INFINITY;
    r->n = 0;
}

static inline void shot_ring_add(ShotRing *r, double now) {
    r->t[r->n % SHOT_RING] = now;
    r->n++;
}

/* threshold hits within window (same unit as now) cut the motors. 0 never does, nor does more
 * than the ring holds. */
static inline int shot_ring_down(const ShotRing *r, uint32_t threshold, double now, double window) {
    if (threshold == 0 || threshold > SHOT_RING) return 0;
    return now - r->t[(r->n - threshold) % SHOT_RING] <= window;
}

/* A copy of the mod's takeoff::returned_home (mod/src/takeoff.rs), same constants: a jump too far
 * for the time it took, landing on the launch point. That is libfpv's Respawn. */
static inline int returned_home(float distance, uint64_t elapsed_ms, const float at[3], const float home[3]) {
    const float jump_speed = 150.0f, jump_slack_m = 5.0f;
    float dx = at[0] - home[0], dy = at[1] - home[1];
    return distance > jump_slack_m + jump_speed * (float)elapsed_ms / 1000.0f && dx * dx + dy * dy <= 0.12f * 0.12f &&
           /* a hitch can put the first sample below the missing floor: still home */
           isfinite(at[2]) && at[2] <= home[2] + 0.18f;
}

#endif
