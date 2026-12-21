/* SPDX-License-Identifier: GPL-3.0-or-later
 * Exercise the real libfpv, worker thread and v16 bridge in a temporary
 * profile. The SDK's empty title image keeps the radio and Configurator disconnected.
 * The synthetic PengVIn surface checks draw commands without opening a window. */
#include "../fpvhost.c"

#define CHECK(x) do { if (!(x)) { fprintf(stderr, "%d: %s (%s)\n", __LINE__, #x, g_bridge.message); exit(1); } } while (0)
#include "test_overlay.h"
static atomic_uint samples;

static uint32_t stream(uintptr_t ctx, uint32_t hz, uint16_t channels, float gain) {
    (void)ctx; CHECK(hz == 48000 && channels == 2 && gain == 1); return 1;
}
static size_t write_samples(uintptr_t ctx, uint32_t id, const float *p, size_t n) {
    (void)ctx; CHECK(id == 1 && n == 960);
    for (size_t i = 0; i < n; ++i) CHECK(isfinite(p[i]));
    atomic_fetch_add(&samples, (unsigned)n);
    return n;
}
static size_t queued(uintptr_t ctx, uint32_t id) { (void)ctx; CHECK(id == 1); return 7 * AUDIO_FRAMES; }
static bool flush(uintptr_t ctx, uint32_t id) { (void)ctx; CHECK(id == 1); return true; }
static void close_stream(uintptr_t ctx, uint32_t id) { (void)ctx; CHECK(id == 1); }

static void beat(void) {
    g_bridge.game_alive = (uint32_t)GetTickCount64() | 1;
    sleep_until_us(monotonic_us() + 10000);
}
static void request(uint32_t cmd, LONG expected) {
    g_bridge.command = cmd;
    LONG req = InterlockedIncrement(&g_bridge.request);
    int64_t expire = monotonic_us() + 30000000;
    while (g_bridge.done != req && monotonic_us() < expire) beat();
    CHECK(g_bridge.done == req && g_bridge.state == expected);
}

int main(void) {
    char tmp[] = "larpfpv-session-XXXXXX", dir[PATH_MAX], ini[PATH_MAX], profile[780];
    CHECK(mkdtemp(tmp) && realpath(tmp, dir) && join_path(ini, sizeof ini, dir, "larpfpv.ini"));
    CHECK(join_path(profile, sizeof profile, dir, "data"));
    FILE *f = fopen(ini, "w");
    CHECK(f && fputs("[settings]\nlocal_profile=1\nanalog_gpu=0\noverlay_key=F4\n", f) >= 0 && !fclose(f));
    const pengvin_host_api_t sdk = {
        .size = sizeof sdk, .abi_version = PENGVIN_MOD_ABI_VERSION,
        .input = {.focus = focus, .window_focused = focused, .pointer_pos = pointer, .set_cursor_visible = cursor},
        .input_ext = {.set_want_text = text, .drain_typed = typed},
        .audio = {.stream_open = stream, .stream_write = write_samples, .stream_queued = queued,
                  .stream_flush = flush, .stream_close = close_stream}};
    const pengvin_overlay_t s = {.size = sizeof s, .width = 1280, .height = 720, .rect = rect,
        .push_clip = clip, .pop_clip = pop, .canvas_create = create, .canvas_update = update,
        .canvas_destroy = destroy, .draw_mesh = mesh};
    FpvBridge *b = fpvhost_start(dir, &sdk);
    CHECK(b == &g_bridge && b->magic == BRIDGE_MAGIC && b->version == BRIDGE_VERSION && !strcmp(b->data_dir, profile));
    CHECK(fpvhost_start(dir, &sdk) == b);
    int64_t expire = monotonic_us() + 60000000;
    while (!atomic_load(&g_ui_ready) && b->state != STATE_FAILED && monotonic_us() < expire) beat();
    CHECK(b->state == STATE_READY && b->opt_count == O_COUNT && b->opt_values[O_NPC_REACTIONS]);
    fpv_configurator_info cfg = {.struct_size = sizeof cfg};
    CHECK(fpv_configurator_get_info(&cfg) == FPV_OK && !cfg.enabled && !b->configurator[0]);
    fpvhost_overlay(&s);
    if (!captured) CHECK(fpvhost_key(PENGVIN_VK_4, true, 0, PENGVIN_MOD_CTRL));
    CHECK(fpvhost_key(PENGVIN_VK_4, false, 0, 0));
    for (int i = 0; i < 4; ++i) { beat(); fpvhost_overlay(&s); }
    CHECK(captured && cursor_visible && (b->overlay_open & 1) && meshes && textures && !depth);
    CHECK(fpvhost_key(PENGVIN_VK_4, true, 0, PENGVIN_MOD_CTRL));
    CHECK(fpvhost_key(PENGVIN_VK_4, false, 0, 0));
    CHECK(!captured && !cursor_visible && !b->overlay_open);

    _Alignas(16) float cam[48] = {0};
    b->spawn[0] = 100;
    b->spawn[1] = 200;
    b->spawn[2] = b->ground = 30;
    request(CMD_SPAWN, STATE_FLYING);
    __atomic_store_n(&b->camera, (uintptr_t)cam, __ATOMIC_SEQ_CST);
    expire = monotonic_us() + 15000000;
    while ((b->writes < 20 || !atomic_load(&samples)) && monotonic_us() < expire) beat();
    CHECK(b->writes >= 20 && atomic_load(&samples));
    __atomic_store_n(&b->camera, 0, __ATOMIC_SEQ_CST);
    while (b->writing && monotonic_us() < expire) beat();
    CHECK(!b->writing && finite3(&cam[20]) && cam[28] >= 20 && cam[28] <= 150);
    int16_t sectors[2];
    memcpy(sectors, &cam[23], 4);
    CHECK(fabsf(cam[20] + 32 * sectors[0] - 100) < 5 && fabsf(cam[21] + 32 * sectors[1] - 200) < 5);
    LONG writes = b->writes;
    request(CMD_PARK, STATE_PARKED);
    request(CMD_RESUME, STATE_FLYING);
    request(CMD_FLIP, STATE_FLYING);
    request(CMD_DESPAWN, STATE_READY);
    CHECK(writes == b->writes);
    fpvhost_stop();
    fpvhost_stop();
    CHECK(!b->magic && !atomic_load(&g_ui_ready));
    printf("PASS: real libfpv, %u Ctrl+4 meshes, %u samples, %d camera writes, park/return/flip, detach and shutdown\n",
           meshes, atomic_load(&samples), (int)writes);
    return 0;
}
