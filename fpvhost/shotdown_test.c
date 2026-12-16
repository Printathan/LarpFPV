/* Offline check of shotdown.h, no game and no Windows needed. Exits 1 at the first thing that is
 * wrong, 0 if all is well.
 * Build: gcc -O2 -o shotdown_test fpvhost/shotdown_test.c -lm */
#include <stdio.h>

#include "shotdown.h"

static int g_checks_passed;

#define CHECK(c, ...)                     \
    do {                                  \
        if (!(c)) {                       \
            printf("FAIL: " __VA_ARGS__); \
            return 1;                     \
        }                                 \
        g_checks_passed++;                \
    } while (0)

/* Hits at t0, t0 + step, ...; 1 if the ring says down after the count-th. */
static int down_after(uint32_t start, uint32_t threshold, int count, double step) {
    ShotRing r;
    shot_ring_clear(&r);
    r.n = start;
    double t = 1000.0;
    for (int i = 0; i < count; i++, t += step) shot_ring_add(&r, t);
    return shot_ring_down(&r, threshold, t - step, 20.0);
}

int main(void) {
    CHECK(kick_hits(2, 0) == 1, "one hit\n");
    CHECK(kick_hits(8, 0) == 4, "four hits\n");
    CHECK(kick_hits(2, 0xFFFFFFFEu) == 2, "two hits across the counter's wrap\n");
    CHECK(kick_hits(6, 6) == 0, "no new hit\n");

    static const uint32_t starts[2] = {0u, 0xFFFFFFF0u}; /* the second crosses n's wrap */
    for (int i = 0; i < 2; i++) {
        uint32_t s = starts[i];
        CHECK(!down_after(s, 0, 20, 0.1), "threshold 0 never cuts (start %u)\n", s);
        CHECK(!down_after(s, 1, 0, 0.1), "no hit, not down (start %u)\n", s);
        CHECK(down_after(s, 1, 1, 0.1), "threshold 1: down at the first hit (start %u)\n", s);
        CHECK(!down_after(s, 4, 3, 0.3), "3 hits in 1 s are not 4 (start %u)\n", s);
        CHECK(down_after(s, 4, 4, 0.3), "4 hits in 1 s cut (start %u)\n", s);
        CHECK(!down_after(s, 4, 4, 25.0 / 3.0), "4 hits over 25 s do not (start %u)\n", s);
        CHECK(down_after(s, 4, 30, 0.3), "many hits still cut (start %u)\n", s);
        CHECK(!down_after(s, 16, 15, 0.1), "15 hits are not 16 (start %u)\n", s);
        CHECK(down_after(s, 16, 16, 0.1), "16 hits cut (start %u)\n", s);
        CHECK(!down_after(s, 17, 40, 0.1), "17 is more than the ring holds: never (start %u)\n", s);
    }

    const float home[3] = {100.0f, 200.0f, 30.0f};
    const float at_home[3] = {100.05f, 200.0f, 30.1f}, off[3] = {101.0f, 200.0f, 30.0f}, above[3] = {100.0f, 200.0f, 30.5f};
    CHECK(returned_home(300.0f, 10, at_home, home), "a 300 m jump home in 10 ms is a respawn\n");
    CHECK(!returned_home(0.3f, 10, at_home, home), "a 0.3 m flip is not\n");
    CHECK(!returned_home(300.0f, 10, off, home), "ending 1 m from home is not\n");
    CHECK(!returned_home(300.0f, 10, above, home), "landing 0.5 m above home is not\n");
    CHECK(!returned_home(300.0f, 2000, at_home, home), "300 m in 2 s is flying, not a jump\n");
    printf("shotdown_test OK (%d checks)\n", g_checks_passed);
    return 0;
}
