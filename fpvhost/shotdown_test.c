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

int main(void) {
    CHECK(kick_hits(2, 0) == 1, "one hit\n");
    CHECK(kick_hits(8, 0) == 4, "four hits\n");
    CHECK(kick_hits(2, 0xFFFFFFFEu) == 2, "two hits across the counter's wrap\n");
    CHECK(kick_hits(6, 6) == 0, "no new hit\n");
    printf("shotdown_test OK (%d checks)\n", g_checks_passed);
    return 0;
}
