/* SPDX-License-Identifier: GPL-3.0-or-later
 * A validating headless PengVIn compositor for the host and package tests. */
#include <math.h>
static bool captured, cursor_visible;
static void cursor(uintptr_t ctx, bool on) { (void)ctx; CHECK(captured); cursor_visible = on; }
static unsigned meshes, textures, depth;

static bool focused(void) { return true; }
static bool focus(uintptr_t ctx, bool on) { (void)ctx; captured = on; return true; }
static bool pointer(float *x, float *y) { *x = 620; *y = 360; return true; }
static void text(uintptr_t ctx, bool on) { (void)ctx; (void)on; }
static size_t typed(uintptr_t ctx, uint32_t *out, size_t cap) { (void)ctx; (void)out; (void)cap; return 0; }

static void rect(uintptr_t ctx, float x, float y, float w, float h, float r, float g, float b, float a, float radius) {
    (void)ctx; (void)x; (void)y; (void)r; (void)g; (void)b; (void)radius;
    CHECK(w > 0 && h > 0 && a > 0);
}
static void clip(uintptr_t ctx, float x, float y, float w, float h) {
    (void)ctx; (void)x; (void)y; CHECK(w > 0 && h > 0); ++depth;
}
static void pop(uintptr_t ctx) { (void)ctx; CHECK(depth == 1); --depth; }
static uint32_t create(uintptr_t ctx, uint32_t w, uint32_t h) { (void)ctx; CHECK(w && h); return ++textures; }
static int update(uintptr_t ctx, uint32_t id, const uint8_t *p, size_t n, uint32_t stride) {
    (void)ctx; CHECK(id && p && n && stride && n % stride == 0); return 1;
}
static void destroy(uintptr_t ctx, uint32_t id) { (void)ctx; CHECK(id); }
static void mesh(uintptr_t ctx, uint32_t id, const pengvin_mesh_vertex_t *v, size_t nv, const uint32_t *idx, size_t ni) {
    (void)ctx; CHECK(id <= textures && depth == 1 && nv && ni && ni % 3 == 0);
    for (size_t i = 0; i < ni; ++i) CHECK(idx[i] < nv && isfinite(v[idx[i]].x + v[idx[i]].y));
    ++meshes;
}
