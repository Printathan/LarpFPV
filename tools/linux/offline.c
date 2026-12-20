/* SPDX-License-Identifier: GPL-3.0-or-later
 * Smoke-test the packaged shared objects through the public PengVIn C ABI.
 * No title, graphics context, physical controller, or existing user profile.
 */
#define _GNU_SOURCE
#include <pengvin_mod.h>
#include <dlfcn.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#define CHECK(expr) do { if (!(expr)) { fprintf(stderr, "line %d: %s\n", __LINE__, #expr); exit(1); } } while (0)
#include "../../fpvhost/linux/test_overlay.h"
static bool blocked, offline, stopped;

static void unexpected(void) {
    fputs("Unexpected host call in offline mode\n", stderr);
    abort();
}
static pengvin_utf8_t utf8(const char *s) {
    return (pengvin_utf8_t){(const uint8_t *)s, strlen(s)};
}
static void log_message(uintptr_t ctx, pengvin_log_level_t level, pengvin_utf8_t msg) {
    (void)ctx; (void)level;
    printf("%.*s\n", (int)msg.len, (const char *)msg.data);
    if (memmem(msg.data, msg.len, "Offline loader", 14)) offline = true;
    if (memmem(msg.data, msg.len, "LarpFPV stopped", 15)) stopped = true;
}
static uint32_t no_audio(uintptr_t ctx, uint32_t hz, uint16_t channels, float gain) {
    (void)ctx; (void)gain;
    CHECK(hz == 48000 && channels == 2);
    return 0;
}
static void block(uintptr_t ctx, uint32_t mask) { (void)ctx; blocked = mask != 0; }

int main(int argc, char **argv) {
    CHECK(argc == 2);
    char *dir = realpath(argv[1], NULL);
    char tmp[] = "larpfpv-abi-XXXXXX", profile[PATH_MAX];
    CHECK(dir && mkdtemp(tmp) && realpath(tmp, profile) && chdir(profile) == 0);
    CHECK(setenv("HOME", profile, 1) == 0 && setenv("LIBFPV_DATA_DIR", profile, 1) == 0);
    FILE *ini = fopen("larpfpv.ini", "w");
    CHECK(ini && fputs("[settings]\nlocal_profile=1\nanalog_gpu=0\noverlay_key=F4\n", ini) >= 0 && !fclose(ini));

    char *path = NULL;
    CHECK(asprintf(&path, "%s/liblarpfpv_pengvin.so", dir) > 0);
    void *plugin = dlopen(path, RTLD_NOW | RTLD_LOCAL);
    if (!plugin) { fprintf(stderr, "%s\n", dlerror()); return 1; }
    pengvin_mod_entry_fn entry = (pengvin_mod_entry_fn)dlsym(plugin, PENGVIN_MOD_ENTRY_SYMBOL);
    CHECK(entry);

    // Rust requires non-null function pointers even for unused SDK functions.
    static pengvin_host_api_t host;
    void (*fail)(void) = unexpected;
    _Static_assert(sizeof host % sizeof fail == 0, "unexpected host layout");
    for (size_t i = 0; i < sizeof host; i += sizeof fail)
        memcpy((unsigned char *)&host + i, &fail, sizeof fail);
    host.size = sizeof host;
    host.abi_version = PENGVIN_MOD_ABI_VERSION;
    host.ctx = 0;
    host.title_timestamp = host.title_image_size = 0;
    host.title_base = 1; // a partial/off-version title must be rejected before access
    host.mod_id = utf8("LarpFPV");
    host.mod_dir = utf8(dir);
    host.data_dir = utf8(profile);
    host.log = log_message;
    host.input.window_focused = focused;
    host.input.focus = focus;
    host.input.pointer_pos = pointer;
    host.input.block_title = block;
    host.input_ext.set_want_text = text;
    host.input_ext.drain_typed = typed;
    host.audio.stream_open = no_audio;
    pengvin_mod_callbacks_t cb = {.size = sizeof cb};
    CHECK(!entry(&host, &cb) && !cb.user && !offline);
    host.title_base = 0;
    CHECK(entry(&host, &cb) && offline && cb.user && cb.tick && cb.on_key &&
          cb.on_mouse && cb.on_gamepad && cb.overlay && cb.shutdown);
    CHECK(access("larp_fpv.toml", R_OK) == 0 && access("fpvhost.log", R_OK) == 0);

    pengvin_pad_t pad = {.buttons = 1, .right_x = 0.5f};
    CHECK(!cb.on_gamepad(cb.user, 0, true, &pad) && pad.buttons == 1 && pad.right_x == 0.5f);
    // An overlay callback establishes the display and the configured toggle.
    // Fill all unused SDK functions with valid pointers for the Rust binding.
    pengvin_overlay_t s;
    _Static_assert(sizeof s % sizeof fail == 0, "unexpected overlay layout");
    for (size_t i = 0; i < sizeof s; i += sizeof fail)
        memcpy((unsigned char *)&s + i, &fail, sizeof fail);
    s.size = sizeof s;
    s.ctx = 0;
    s.width = 1280; s.height = 720;
    s.rect = rect; s.push_clip = clip; s.pop_clip = pop;
    s.canvas_create = create; s.canvas_update = update;
    s.canvas_destroy = destroy; s.draw_mesh = mesh;
    for (unsigned i = 0; i < 3000 && !meshes; ++i) {
        cb.tick(cb.user, i, 0.01, false);
        cb.overlay(cb.user, &s);
        if (!captured && !(i % 10)) {
            cb.on_key(cb.user, PENGVIN_VK_F4, true, 0, 0);
            cb.on_key(cb.user, PENGVIN_VK_F4, false, 0, 0);
        }
        usleep(10000);
    }
    cb.tick(cb.user, 3000, 0.01, true);
    CHECK(captured && blocked && meshes && textures && !depth);
    CHECK(cb.on_key(cb.user, PENGVIN_VK_F4, true, 0, 0));
    CHECK(cb.on_key(cb.user, PENGVIN_VK_F4, false, 0, 0));
    CHECK(!captured);
    cb.shutdown(cb.user);
    CHECK(stopped);
    printf("PengVIn entry, title guard, temporary profile, F4 and shutdown passed (%s)\n", profile);
    free(path);
    free(dir);
    return 0;
}
