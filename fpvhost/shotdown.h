/* Shot hits on the drone, pure C (no Windows headers) so shotdown_test.c can check it natively. */
#ifndef SHOTDOWN_H
#define SHOTDOWN_H
#include <stdint.h>

/* Hits between two looks at the mod's kick_seq, which goes up by 2 per hit. Unsigned, so a wrap of
 * the counter is defined. */
static inline uint32_t kick_hits(uint32_t seq, uint32_t seen) { return (seq - seen) / 2u; }

#endif
