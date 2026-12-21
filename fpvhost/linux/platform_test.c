/* SPDX-License-Identifier: GPL-3.0-or-later
 * Linux offline checks. Use the actual ABI headers with a small fake PengVIn
 * surface, audio endpoint and deterministic libfpv inputs. Link unused sections
 * out so no game, device, user profile or running simulator is required. */
#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include <unistd.h>
#include <string.h>
/* Supply a deterministic clipboard client without using a display or process. */
static int test_access(const char *path, int mode) {
    return mode == X_OK ? strcmp(path, "/usr/bin/wl-paste") : access(path, mode);
}
#define access test_access
#include "../fpvhost.c"
#undef access

#define CHECK(x) do { if (!(x)) { fprintf(stderr, "%d: %s\n", __LINE__, #x); exit(1); } } while (0)

static bool open_ui, focused = true, captured, allow_focus = true, busy, ctrl;
static unsigned uploads, draws, rev = 1, clips, presses, texts, looks;
static float screen_x, screen_y;
static unsigned queued, written, flushes, closed;

uint32_t fpv_preset_count(void) { return 1; }
const char *fpv_preset_name(uint32_t i) { CHECK(!i); return "test quad"; }
fpv_result fpv_cli_exec(const char *cmd, char **out) {
    if (busy) return FPV_ERROR_BUSY;
    *out = strdup(!strcmp(cmd, "save") ? "# saving" : "ok");
    return FPV_OK;
}
void fpv_free(void *p) { free(p); }
const char *fpv_last_error(void) { return "test error"; }
void fpv_input_key(int key, int down) { if (key == FPV_KEY_F4 && down) open_ui = !open_ui; }
void fpv_input_mouse_look(float x, float y) { CHECK(x == 10 && y == -2); ++looks; }
int fpv_overlay_wants_input(void) { return open_ui; }
int fpv_overlay_wants_text(void) { return open_ui; }
void fpv_overlay_set_open(int open) { open_ui = open; }
void fpv_overlay_set_toggle_key(int key) { CHECK(key == FPV_KEY_F4); }
void fpv_overlay_set_display(float w, float h, float scale) { CHECK(w == 1280 && h == 720 && scale == 1); }
void fpv_overlay_mouse_move(float x, float y) { screen_x = x; screen_y = y; }
void fpv_overlay_mouse_button(int b, int down) { CHECK(b == 0); presses += down; }
void fpv_overlay_mouse_wheel(float x, float y) { CHECK(!x && y == -1); }
void fpv_overlay_text(const char *s) { CHECK(!strcmp(s, "aéλ🚁")); ++texts; }
static bool focus(uintptr_t c, bool on) { CHECK(c == 12); return captured = on && allow_focus; }
static bool window_focused(void) { return focused; }
static bool key_held(uint8_t vk) { return ctrl && vk == PENGVIN_VK_LCONTROL; }
static bool absolute, cursor_visible;
static float pointer_x, pointer_y;
static void cursor(uintptr_t ctx, bool on) {
    CHECK(ctx == 12 && captured);
    cursor_visible = on;
}
static bool pointer(float *x, float *y) {
    if (!absolute) return false;
    *x = pointer_x;
    *y = pointer_y;
    return true;
}
/* A locked Wayland pointer keeps reporting its last absolute position.
 * Only an explicit host cursor request releases mouse look for a mod menu. */
static void move_pointer(int dx, int dy) {
    if (cursor_visible) {
        pointer_x += dx;
        pointer_y += dy;
    }
    CHECK(fpvhost_mouse(0, cursor_visible ? 0 : dx, cursor_visible ? 0 : dy, 0));
}
static void typing(uintptr_t c, bool on) { CHECK(c == 13); (void)on; }
static size_t drain(uintptr_t c, uint32_t *out, size_t n) {
    CHECK(c == 13 && n >= 6);
    uint32_t chars[] = {'a', 0xe9, 0x3bb, 0x1f681, 9, 0xd800};
    memcpy(out, chars, sizeof chars);
    return 6;
}

fpv_result fpv_texture_get(uint64_t id, fpv_texture *out) {
    static const uint8_t rgba[] = {11, 22, 33, 44};
    CHECK(id == FPV_TEXTURE_OVERLAY_FONT);
    *out = (fpv_texture){1, 1, rgba, rev};
    return FPV_OK;
}
const fpv_draw_data *fpv_overlay_render(float dt) {
    CHECK(dt >= 0);
    static const fpv_draw_vertex v[] = {
        {.color = 0}, {.color = 0}, {{3, 4}, {0, 0}, 0xff0000ff}, {{5, 4}, {1, 0}, 0xff00ff00}, {{3, 6}, {0, 1}, 0xffff0000}};
    static const uint32_t idx[] = {0, 1, 2, 3};
    static const fpv_draw_cmd cmd = {{0, 2, 640, 362}, FPV_TEXTURE_OVERLAY_FONT, 1, 3, 1};
    static const fpv_draw_list list = {v, 5, idx, 4, &cmd, 1};
    static const fpv_draw_data dd = {{1280, 720}, 1, &list, 5, 4};
    return open_ui ? &dd : NULL;
}
static void rect(uintptr_t c, float x, float y, float w, float h, float r, float g, float b, float a, float radius) {
    CHECK(c == 14 && !(x + y + r + g + b + radius) && w == 1280 && h == 720 && a > .3f && a < .4f);
}
static void clip(uintptr_t c, float x, float y, float w, float h) {
    CHECK(c == 14 && !x && y == 2 && w == 640 && h == 360 && !clips); ++clips;
}
static void pop(uintptr_t c) { CHECK(c == 14 && clips == 1); --clips; }
static uint32_t canvas(uintptr_t c, uint32_t w, uint32_t h) { CHECK(c == 14 && w == 1 && h == 1); return 42; }
static int update(uintptr_t c, uint32_t id, const uint8_t *bytes, size_t n, uint32_t stride) {
    CHECK(c == 14 && id == 42 && bytes[3] == 44 && n == 4 && stride == 4); ++uploads; return 1;
}
static void mesh(uintptr_t c, uint32_t id, const pengvin_mesh_vertex_t *v, size_t n, const uint32_t *idx, size_t count) {
    CHECK(c == 14 && id == 42 && clips == 1 && n == 3 && count == 3);
    CHECK(!idx[0] && idx[2] == 2 && v[0].x == 3 && v[1].u == 1 && v[2].v == 1);
    CHECK(v[0].r == 1 && v[1].g == 1 && v[2].b == 1 && v[2].a == 1 && !v[2].r);
    ++draws;
}

static int paste_output[2], paste_errors[2];
static bool refuse_client;
static unsigned launches;
static int32_t run_program(uintptr_t ctx, const pengvin_program_run_t *run, pengvin_program_started_t *started) {
    CHECK(ctx == 16 && run->size == sizeof *run && started->size == sizeof *started);
    CHECK(!run->flags && !run->extra && run->input == -1 && run->argc == 4);
    CHECK(!strcmp(run->argv[0], "/usr/bin/wl-paste") && !strcmp(run->argv[1], "--no-newline"));
    CHECK(!strcmp(run->argv[2], "--type") && !strcmp(run->argv[3], "text"));
    ++launches;
    if (refuse_client) return ENOSYS;
    CHECK(!pipe(paste_output) && !pipe(paste_errors));
    started->output = paste_output[0];
    started->errors = paste_errors[0];
    return 0;
}
static void check_closed(void) {
    CHECK(!g_paste.active && g_paste.output < 0 && g_paste.errors < 0 && !g_paste.length && !g_paste.bytes[0]);
    CHECK(fcntl(paste_output[0], F_GETFD) == -1 && errno == EBADF);
    CHECK(fcntl(paste_errors[0], F_GETFD) == -1 && errno == EBADF);
}
enum paste_case { PASTE_OK, PASTE_CANCEL, PASTE_ERROR, PASTE_TIMEOUT, PASTE_REFUSED };
static void check_paste(enum paste_case test) {
    const char msg[] = "aéλ🚁";
    unsigned initial = texts;
    unsigned before = launches;
    ctrl = true;
    refuse_client = test == PASTE_REFUSED;
    CHECK(fpvhost_key('V', true, 0, PENGVIN_MOD_CTRL) && launches == before);
    CHECK(fpvhost_key('V', false, 0, PENGVIN_MOD_CTRL));
    CHECK(!clipboard_poll() && launches == before + 1);
    if (refuse_client) {
        ctrl = refuse_client = false;
        CHECK(!g_paste.active && texts == initial);
        return;
    }
    CHECK(fcntl(paste_output[0], F_GETFL) & O_NONBLOCK);
    CHECK(fcntl(paste_errors[0], F_GETFL) & O_NONBLOCK);
    CHECK(write(paste_output[1], msg, sizeof msg - 1) == sizeof msg - 1);
    CHECK(!clipboard_poll() && g_paste.length == sizeof msg - 1);
    CHECK(!close(paste_output[1]));
    CHECK(!clipboard_poll() && g_paste.output >= 0 && texts == initial);
    if (test == PASTE_ERROR) CHECK(write(paste_errors[1], "!", 1) == 1);
    CHECK(!close(paste_errors[1]));
    if (test == PASTE_CANCEL) clipboard_cancel_text();
    if (test == PASTE_TIMEOUT) g_paste.deadline = 0;
    if (test == PASTE_OK) CHECK(!clipboard_poll() && g_paste.output >= 0 && texts == initial);
    ctrl = false;
    CHECK(!clipboard_poll() && texts == initial + (test == PASTE_OK));
    check_closed();
}

static void check_overlay(void) {
    const pengvin_overlay_t s = {.size = sizeof s, .ctx = 14, .width = 1280, .height = 720, .rect = rect,
        .push_clip = clip, .pop_clip = pop, .canvas_create = canvas, .canvas_update = update, .draw_mesh = mesh};
    CHECK(fpvhost_parse_overlay_key("f4") == FPV_KEY_F4 && fpvhost_parse_overlay_key("F1") == FPV_KEY_F1);
    CHECK(!fpvhost_parse_overlay_key("f2") && !fpvhost_parse_overlay_key("F3") && !fpvhost_parse_overlay_key("F8"));
    g_overlay_key = FPV_KEY_F4;
    atomic_store(&g_ui_ready, true);
    fpvhost_overlay(&s);
    CHECK(!fpvhost_key(PENGVIN_VK_F4, true, 0, PENGVIN_MOD_ALT));
    CHECK(!fpvhost_key(PENGVIN_VK_F2, true, 0, 0) && !open_ui);
    CHECK(!fpvhost_key(PENGVIN_VK_F4, true, 0, 0) && !open_ui);
    CHECK(!fpvhost_key(PENGVIN_VK_F4, true, 0, PENGVIN_MOD_CTRL) && !open_ui);
    CHECK(!fpvhost_key(PENGVIN_VK_4, true, 0, 0) && !open_ui);
    CHECK(!fpvhost_key(PENGVIN_VK_4, true, 0, PENGVIN_MOD_CTRL | PENGVIN_MOD_ALT) && !open_ui);
    CHECK(!fpvhost_key(PENGVIN_VK_4, true, 1, PENGVIN_MOD_CTRL) && !open_ui);
    focused = false;
    CHECK(!fpvhost_key(PENGVIN_VK_4, true, 0, PENGVIN_MOD_CTRL) && !open_ui);
    focused = true;
    CHECK(fpvhost_key(PENGVIN_VK_4, true, 0, PENGVIN_MOD_CTRL) && open_ui && captured && g_bridge.overlay_open == 1);
    CHECK(fpvhost_key(PENGVIN_VK_4, true, 1, PENGVIN_MOD_CTRL) && open_ui);
    CHECK(fpvhost_key(PENGVIN_VK_4, true, 2, 0) && open_ui);
    CHECK(fpvhost_key(PENGVIN_VK_4, false, 0, 0));
    CHECK(fpvhost_key(PENGVIN_VK_F4, true, 0, 0) && open_ui);
    CHECK(fpvhost_key(PENGVIN_VK_4, true, 0, 0) && open_ui);
    CHECK(fpvhost_key(PENGVIN_VK_4, false, 0, 0) && open_ui);
    CHECK(fpvhost_mouse(1, 5, -7, -1) && screen_x == 645 && screen_y == 353 && presses == 1);
    fpvhost_overlay(&s);
    fpvhost_overlay(&s);
    CHECK(draws == 2 && uploads == 1 && !clips && texts == 2);
    absolute = true;
    pointer_x = 620;
    pointer_y = 360;
    move_pointer(0, 0);
    CHECK(screen_x == 620 && screen_y == 360);
    move_pointer(17, -9);
    CHECK(screen_x == 637 && screen_y == 351);
    CHECK(cursor_visible);
    CHECK(fpvhost_mouse(1, 0, 0, 0) && presses == 2);
    move_pointer(-4, 10);
    CHECK(screen_x == 633 && screen_y == 361 && cursor_visible);
    CHECK(fpvhost_mouse(1, 0, 0, 0));
    rev++;
    focused = false;
    fpvhost_overlay(&s);
    CHECK(uploads == 2 && texts == 2 && !g_buttons);
    focused = true;
    check_paste(PASTE_OK);
    check_paste(PASTE_CANCEL);
    check_paste(PASTE_ERROR);
    check_paste(PASTE_TIMEOUT);
    check_paste(PASTE_REFUSED);
    CHECK(fpvhost_key(PENGVIN_VK_4, true, 0, PENGVIN_MOD_CTRL) && !open_ui && !captured && !g_bridge.overlay_open);
    CHECK(fpvhost_key(PENGVIN_VK_4, false, 0, 0));
    CHECK(!cursor_visible);
    allow_focus = false;
    CHECK(fpvhost_key(PENGVIN_VK_4, true, 0, PENGVIN_MOD_CTRL) && !open_ui && !captured);
    CHECK(fpvhost_key(PENGVIN_VK_4, false, 0, 0));
    CHECK(!cursor_visible);
    CHECK(!fpvhost_mouse(0, 10, -2, 0));
    g_bridge.track.mode = REPLAY_FREE;
    CHECK(fpvhost_mouse(0, 10, -2, 0) && looks == 1);
    allow_focus = true;
    CHECK(fpvhost_key(PENGVIN_VK_4, true, 0, PENGVIN_MOD_CTRL) && cursor_visible);
    ui_shutdown();
    CHECK(!cursor_visible && !captured);
}

fpv_result fpv_audio_configure(uint32_t rate, uint32_t channels) { CHECK(rate == 48000 && channels == 2); return FPV_OK; }
uint32_t fpv_audio_read(float *out, uint32_t frames) {
    CHECK(frames == 480);
    for (unsigned i = 0; i < frames * 2; ++i) out[i] = (i & 1) ? .2f : -.2f;
    return frames;
}
static uint32_t stream(uintptr_t c, uint32_t rate, uint16_t channels, float gain) {
    CHECK(c == 15 && rate == 48000 && channels == 2 && gain == 1); return 9;
}
static size_t queue(uintptr_t c, uint32_t h) { CHECK(c == 15 && h == 9); return queued; }
static size_t submit(uintptr_t c, uint32_t h, const float *samples, size_t n) {
    CHECK(c == 15 && h == 9 && samples[0] < 0 && samples[1] > 0);
    if (!written) { CHECK(n == 960); n /= 2; } /* partial write */
    else if (written == 480) CHECK(n == 480);
    written += n;
    queued += n / 2;
    if (queued >= 3840) g_bridge.state = STATE_PARKED;
    return n;
}
static bool flush(uintptr_t c, uint32_t h) {
    CHECK(c == 15 && h == 9); ++flushes; atomic_store(&g_stopping, true); return true;
}
static void stream_close(uintptr_t c, uint32_t h) { CHECK(c == 15 && h == 9); ++closed; }

static void check_settings(void) {
    char dir[] = "/tmp/larpfpv-é-XXXXXX";
    CHECK(mkdtemp(dir));
    CHECK(join_path(g_ini, sizeof g_ini, dir, "larpfpv.ini"));
    CHECK(join_path(g_toml, sizeof g_toml, dir, "larp_fpv.toml"));
    CHECK(join_path(g_custom_rates, sizeof g_custom_rates, dir, "custom_rates.txt"));
    FILE *f = fopen(g_ini, "w");
    CHECK(f && fputs("[settings]\r\nVIDEO = 1 ; keep\r\ncamera_hz = 8000\r\n[other]\r\nvideo=9", f) >= 0 && !fclose(f));
    f = fopen(g_toml, "w");
    CHECK(f && fputs("[mod]\npeds = false # retain\n", f) >= 0 && !fclose(f));
    load_settings();
    CHECK(g_opt[O_VIDEO] && !g_opt[O_NPC_REACTIONS] && g_camera_hz == 2000);
    g_opt[O_VIDEO] = 0;
    save_settings();
    CHECK(!setting_int("video", 1) && setting_int("npc_reactions", 99) == 99);
    char text[4096] = "";
    f = fopen(g_ini, "r");
    CHECK(f && fread(text, 1, sizeof text - 1, f) && !fclose(f));
    CHECK(strstr(text, "VIDEO = 0 ; keep") && strstr(text, "[other]\r\nvideo=9"));
    char settings[PATH_MAX];
    snprintf(g_bridge.data_dir, sizeof g_bridge.data_dir, "%s", dir);
    CHECK(join_path(settings, sizeof settings, dir, "settings.json"));
    f = fopen(settings, "w");
    CHECK(f && fputs("{\"preset\":\"test-quad\"}\n", f) >= 0 && !fclose(f));
    const char rates[] = "defaults\nset roll_expo = 29\nsave";
    ui_paste_rates();
    CHECK(g_paste.output >= 0 && write(paste_output[1], rates, sizeof rates - 1) == sizeof rates - 1);
    CHECK(!close(paste_output[1]) && !close(paste_errors[1]));
    CHECK(!clipboard_poll() && clipboard_poll() && !strcmp(g_paste_rates_status, "applied 1 line"));
    check_closed();
    CHECK(!unlink(settings));
    g_bridge.data_dir[0] = 0;
    int lines;
    busy = true;
    CHECK(import_rates("set roll_expo = 32", &lines) && !lines);
    f = fopen(g_custom_rates, "r");
    CHECK(f && fgets(text, sizeof text, f) && !strcmp(text, "set roll_expo = 29\n") && !fclose(f));
    CHECK(!unlink(g_custom_rates) && !unlink(g_ini) && !unlink(g_toml) && !rmdir(dir));
}

static void check_camera(void) {
    _Alignas(16) float cam[40] = {0};
    fpv_camera c = {.position = {98, -36, 8}, .forward = {0, 1, 0}, .up = {0, 0, 1}, .right = {1, 0, 0},
                    .fov_y_degrees = 161};
    g_bridge.camera = (uintptr_t)cam;
    write_camera(&c);
    int16_t sectors[2];
    memcpy(sectors, &cam[23], 4);
    CHECK(g_bridge.writes == 1 && !g_bridge.writing && cam[20] == 2 && cam[21] == -4 && cam[22] == 8);
    CHECK(sectors[0] == 3 && sectors[1] == -1 && cam[28] == 150);
    cam[0] = 1; /* reused camera */
    write_camera(&c);
    g_bridge.camera = 0;
    write_camera(&c);
    CHECK(g_bridge.writes == 1 && !g_bridge.writing);
}

int main(void) {
    const pengvin_host_api_t sdk = {
        .size = sizeof sdk, .abi_version = PENGVIN_MOD_ABI_VERSION,
        .programs = {.ctx = 16, .run = run_program},
        .input = {.ctx = 12, .focus = focus, .window_focused = window_focused, .pointer_pos = pointer,
                  .set_cursor_visible = cursor, .is_key_down = key_held},
        .input_ext = {.ctx = 13, .set_want_text = typing, .drain_typed = drain},
        .audio = {.ctx = 15, .stream_open = stream, .stream_write = submit, .stream_queued = queue,
                  .stream_flush = flush, .stream_close = stream_close}};
    g_host = &sdk;
    CHECK(!setenv("WAYLAND_DISPLAY", "offline", 1));
    check_settings();
    check_camera();
    check_overlay();
    g_bridge.state = STATE_FLYING;
    start_audio();
    CHECK(g_audio_started && !pthread_join(g_audio_thread, NULL));
    CHECK(queued == 3840 && written == 7680 && closed == 1 && flushes == 1);
    puts("PASS: Linux INI, SDK clipboard and CLI rates, camera, Ctrl+4 mesh, text, focus, free replay input and PCM queue");
    return 0;
}
