/* SPDX-License-Identifier: GPL-3.0-or-later
 * PengVIn lends a surface for one synchronous callback. Upload libfpv's two
 * font atlases only on revision changes, draw its indexed triangles directly,
 * and never keep the surface or any pointer into libfpv draw data. */
typedef struct UiAtlas {
    uint32_t canvas, revision, w, h;
} UiAtlas;

static UiAtlas g_atlas[2];
static pengvin_mesh_vertex_t *g_vertices;
static size_t g_vertex_capacity;
static uint32_t *g_indices;
static size_t g_index_capacity;

static uint32_t ui_atlas(const pengvin_overlay_t *s, uint64_t id) {
    if (id != FPV_TEXTURE_OVERLAY_FONT && id != FPV_TEXTURE_OSD_FONT) return 0;
    fpv_texture t = {0};
    if (fpv_texture_get(id, &t) != FPV_OK || !t.rgba || !t.width || !t.height ||
        t.width > UINT32_MAX / 4 || t.height > SIZE_MAX / (4 * t.width)) return 0;
    UiAtlas *a = &g_atlas[id == FPV_TEXTURE_OSD_FONT];
    if (a->canvas && (a->w != t.width || a->h != t.height)) {
        s->canvas_destroy(s->ctx, a->canvas);
        a->canvas = 0;
    }
    if (a->canvas && a->revision == t.revision) return a->canvas;
    if (!a->canvas) a->canvas = s->canvas_create(s->ctx, t.width, t.height);
    if (!a->canvas) return 0;
    if (!s->canvas_update(s->ctx, a->canvas, t.rgba, (size_t)t.width * t.height * 4, t.width * 4)) {
        s->canvas_destroy(s->ctx, a->canvas);
        a->canvas = 0;
        return 0;
    }
    a->revision = t.revision;
    a->w = t.width;
    a->h = t.height;
    return a->canvas;
}

static bool ui_draw(const pengvin_overlay_t *s, const fpv_draw_data *dd) {
    const float scale = 1.f / 255.f;
    for (uint32_t l = 0; l < dd->list_count; ++l) {
        const fpv_draw_list *list = &dd->lists[l];
        if (!list->vertex_count || !list->index_count) continue;
        if (list->vertex_count > g_vertex_capacity) {
            void *p = realloc(g_vertices, (size_t)list->vertex_count * sizeof *g_vertices);
            if (!p) return false;
            g_vertices = p;
            g_vertex_capacity = list->vertex_count;
        }
        for (uint32_t i = 0; i < list->vertex_count; ++i) {
            const fpv_draw_vertex *v = &list->vertices[i];
            g_vertices[i] = (pengvin_mesh_vertex_t){
                v->pos[0], v->pos[1], v->uv[0], v->uv[1],
                (v->color & 255) * scale, (v->color >> 8 & 255) * scale,
                (v->color >> 16 & 255) * scale, (v->color >> 24) * scale};
        }
        for (uint32_t i = 0; i < list->command_count; ++i) {
            const fpv_draw_cmd *cmd = &list->commands[i];
            if (!cmd->index_count || cmd->vertex_offset >= list->vertex_count ||
                cmd->index_offset >= list->index_count || cmd->index_count > list->index_count - cmd->index_offset)
                continue;
            const float *r = cmd->clip_rect;
            if (!(r[2] > r[0] && r[3] > r[1])) continue;
            uint32_t tex = cmd->texture_id ? ui_atlas(s, cmd->texture_id) : 0;
            if (cmd->texture_id && !tex) return false;
            const uint32_t *idx = list->indices + cmd->index_offset;
            /* Each command has its own scissor. Supply only the span of
             * vertices actually used, not a copy of the list per command. */
            uint32_t lo = UINT32_MAX, hi = 0;
            for (uint32_t j = 0; j < cmd->index_count; ++j) {
                if (idx[j] < lo) lo = idx[j];
                if (idx[j] > hi) hi = idx[j];
            }
            if (hi >= list->vertex_count - cmd->vertex_offset) continue;
            if (lo) {
                if (cmd->index_count > g_index_capacity) {
                    void *p = realloc(g_indices, (size_t)cmd->index_count * sizeof *g_indices);
                    if (!p) return false;
                    g_indices = p;
                    g_index_capacity = cmd->index_count;
                }
                for (uint32_t j = 0; j < cmd->index_count; ++j) g_indices[j] = idx[j] - lo;
                idx = g_indices;
            }
            s->push_clip(s->ctx, r[0], r[1], r[2] - r[0], r[3] - r[1]);
            s->draw_mesh(s->ctx, tex, g_vertices + cmd->vertex_offset + lo, (size_t)(hi - lo) + 1, idx, cmd->index_count);
            s->pop_clip(s->ctx);
        }
    }
    return true;
}

static int ui_key_from_vk(uint8_t vk) {
    if ((vk >= 'A' && vk <= 'Z') || (vk >= '0' && vk <= '9')) return vk;
    if (vk >= PENGVIN_VK_F1 && vk <= PENGVIN_VK_F12) return FPV_KEY_F1 + vk - PENGVIN_VK_F1;
    switch (vk) {
    case PENGVIN_VK_TAB: return FPV_KEY_TAB;
    case PENGVIN_VK_RETURN: return FPV_KEY_ENTER;
    case PENGVIN_VK_ESCAPE: return FPV_KEY_ESCAPE;
    case PENGVIN_VK_SPACE: return FPV_KEY_SPACE;
    case PENGVIN_VK_LEFT: return FPV_KEY_LEFT;
    case PENGVIN_VK_RIGHT: return FPV_KEY_RIGHT;
    case PENGVIN_VK_UP: return FPV_KEY_UP;
    case PENGVIN_VK_DOWN: return FPV_KEY_DOWN;
    case PENGVIN_VK_PRIOR: return FPV_KEY_PAGE_UP;
    case PENGVIN_VK_NEXT: return FPV_KEY_PAGE_DOWN;
    case PENGVIN_VK_HOME: return FPV_KEY_HOME;
    case PENGVIN_VK_END: return FPV_KEY_END;
    case PENGVIN_VK_INSERT: return FPV_KEY_INSERT;
    case PENGVIN_VK_DELETE: return FPV_KEY_DELETE;
    case PENGVIN_VK_BACK: return FPV_KEY_BACKSPACE;
    case PENGVIN_VK_SHIFT:
    case PENGVIN_VK_LSHIFT: return FPV_KEY_LSHIFT;
    case PENGVIN_VK_RSHIFT: return FPV_KEY_RSHIFT;
    case PENGVIN_VK_CONTROL:
    case PENGVIN_VK_LCONTROL: return FPV_KEY_LCTRL;
    case PENGVIN_VK_RCONTROL: return FPV_KEY_RCTRL;
    case PENGVIN_VK_MENU:
    case PENGVIN_VK_LMENU: return FPV_KEY_LALT;
    case PENGVIN_VK_RMENU: return FPV_KEY_RALT;
    default: return FPV_KEY_NONE;
    }
}

/* The same set of bindable keys as the Windows F4 menu. */
static int ui_vk_from_key(int key) {
    if (key <= FPV_KEY_NONE || (key >= FPV_KEY_LSHIFT && key <= FPV_KEY_RALT)) return 0;
    for (int vk = 1; vk < 256; ++vk)
        if (ui_key_from_vk((uint8_t)vk) == key) return vk;
    return 0;
}

/* Input events and the HUD compositor can arrive on different threads. */
static pthread_mutex_t g_ui_lock = PTHREAD_MUTEX_INITIALIZER;
static int g_toggle;
static bool g_interactive, g_key_down[256], g_typing, g_focused, g_menu_chord;
static uint8_t g_buttons;
static float g_cursor_x, g_cursor_y, g_width, g_height;

static bool ui_available(void) {
    return atomic_load(&g_ui_ready) && !atomic_load(&g_stopping) && g_host;
}

static void ui_release_inputs(void) {
    clipboard_cancel_text();
    g_menu_chord = false;
    for (unsigned vk = 0; vk < 256; ++vk) {
        if (g_key_down[vk]) fpv_input_key(ui_key_from_vk((uint8_t)vk), 0);
        g_key_down[vk] = false;
    }
    for (int b = 0; b < 3; ++b)
        if (g_buttons & (1u << b)) fpv_overlay_mouse_button(b, 0);
    g_buttons = 0;
}

static void ui_typing(bool want) {
    if (want == g_typing) return;
    if (!want) clipboard_cancel_text();
    const pengvin_input_ext_api_t *ext = &g_host->input_ext;
    ext->set_want_text(ext->ctx, want);
    g_typing = want;
}

static void ui_interactive(bool open) {
    const pengvin_input_api_t *input = &g_host->input;
    if (open != g_interactive) {
        if (open && !input->focus(input->ctx, true)) {
            /* A different PengVIn menu owns input. Don't draw an
             * unclickable dialog or signal the title to block its controls. */
            fpv_overlay_set_open(0);
            return;
        }
        ui_release_inputs();
        /* Focus routes input, but PengVIn can still lock the pointer on a
         * click. Request the desktop cursor while we own the menu so Wayland
         * keeps sending absolute motion. Release it before dropping focus. */
        input->set_cursor_visible(input->ctx, open);
        if (open) {
            InterlockedExchange(&g_refresh_actions, 1);
            g_cursor_x = g_width * .5f;
            g_cursor_y = g_height * .5f;
        } else {
            ui_typing(false);
            input->focus(input->ctx, false);
            g_toggle = ui_settings_key();
        }
        g_interactive = open;
        logf_("settings window %s", open ? "opened" : "closed");
    }
    InterlockedExchange(&g_bridge.overlay_open, (unsigned)open | ((unsigned)(g_toggle == FPV_KEY_F1) << 1));
}

HOST_API bool fpvhost_key(uint8_t vk, bool down, uint16_t repeats, uint8_t modifiers) {
    if (!ui_available()) return false;
    pthread_mutex_lock(&g_ui_lock);
    int key = ui_key_from_vk(vk);
    bool consumed = g_interactive;
    /* F4 remains the default in shared profiles. Only Ctrl+4 generates that
     * logical key here. Leave explicitly rebound overlay keys alone. */
    if (vk == PENGVIN_VK_4) {
        bool start = down && !repeats && g_toggle == FPV_KEY_F4 &&
            modifiers == PENGVIN_MOD_CTRL && g_host->input.window_focused();
        if (start || (g_menu_chord && (!down || repeats))) {
            if (start) {
                fpv_input_key(g_toggle, 1);
                fpv_input_key(g_toggle, 0);
                ui_interactive(fpv_overlay_wants_input() != 0);
            }
            g_menu_chord = down;
            pthread_mutex_unlock(&g_ui_lock);
            return true;
        }
        g_menu_chord = false;
    }
    bool reserved = key == FPV_KEY_F2 || key == FPV_KEY_F3 ||
        (key == FPV_KEY_F1 && g_toggle != FPV_KEY_F1) ||
        (key == FPV_KEY_F4 && g_toggle == FPV_KEY_F4);
    bool alt_f4 = key == FPV_KEY_F4 && (modifiers & PENGVIN_MOD_ALT);
    if (alt_f4) consumed = false;
    if (g_toggle && key && !reserved && !alt_f4 && g_host->input.window_focused()) {
        bool toggle = key == g_toggle && !(modifiers & PENGVIN_MOD_ALT);
        bool flying = __atomic_load_n(&g_bridge.state, __ATOMIC_ACQUIRE) == STATE_FLYING;
        if (toggle || consumed || flying || g_key_down[vk]) {
            if (!(down && repeats) && !(down && key == g_toggle && !toggle)) {
                if (down && (key == FPV_KEY_TAB || key == FPV_KEY_ESCAPE || key == FPV_KEY_ENTER))
                    clipboard_cancel_text();
                bool paste = g_typing && down && key == 'V' &&
                    (modifiers & (PENGVIN_MOD_CTRL | PENGVIN_MOD_ALT)) == PENGVIN_MOD_CTRL &&
                    clipboard_request_text();
                if (!paste) fpv_input_key(key, down);
                g_key_down[vk] = down && !paste;
                ui_interactive(fpv_overlay_wants_input() != 0);
            }
            consumed |= toggle;
        }
    }
    pthread_mutex_unlock(&g_ui_lock);
    return consumed;
}

static void ui_mouse_move(int32_t dx, int32_t dy) {
    float x, y;
    /* Prefer host coordinates, with relative motion as a fallback. */
    if (!g_host->input.pointer_pos(&x, &y)) {
        x = g_cursor_x + (float)dx;
        y = g_cursor_y + (float)dy;
    }
    g_cursor_x = fmaxf(0, fminf(g_width - 1, x));
    g_cursor_y = fmaxf(0, fminf(g_height - 1, y));
    fpv_overlay_mouse_move(g_cursor_x, g_cursor_y);
}

HOST_API bool fpvhost_mouse(uint8_t buttons, int32_t dx, int32_t dy, int32_t wheel) {
    if (!ui_available()) return false;
    pthread_mutex_lock(&g_ui_lock);
    bool consumed = g_interactive;
    if (g_host->input.window_focused()) {
        if (consumed) {
            if (buttons & ~g_buttons) clipboard_cancel_text();
            ui_mouse_move(dx, dy);
            for (int b = 0; b < 3; ++b)
                if ((buttons ^ g_buttons) & (1u << b)) fpv_overlay_mouse_button(b, (buttons >> b) & 1);
            g_buttons = buttons;
            if (wheel) fpv_overlay_mouse_wheel(0.f, (float)wheel);
        } else if (__atomic_load_n(&g_bridge.track.mode, __ATOMIC_ACQUIRE) == REPLAY_FREE) {
            fpv_input_mouse_look((float)dx, (float)dy);
            consumed = true;
        }
    }
    pthread_mutex_unlock(&g_ui_lock);
    return consumed;
}

static void ui_text(void) {
    const pengvin_input_ext_api_t *ext = &g_host->input_ext;
    uint32_t cp[64];
    size_t n = ext->drain_typed(ext->ctx, cp, 64);
    char text[64 * 4 + 1];
    size_t len = 0;
    for (size_t i = 0; i < n && i < 64; ++i) {
        uint32_t c = cp[i];
        if (c < 32 || c == 127 || (c >= 0xd800 && c <= 0xdfff) || c > 0x10ffff) continue;
        if (c < 0x80) text[len++] = (char)c;
        else {
            if (c < 0x800) text[len++] = (char)(0xc0 | c >> 6);
            else {
                if (c < 0x10000) text[len++] = (char)(0xe0 | c >> 12);
                else {
                    text[len++] = (char)(0xf0 | c >> 18);
                    text[len++] = (char)(0x80 | (c >> 12 & 63));
                }
                text[len++] = (char)(0x80 | (c >> 6 & 63));
            }
            text[len++] = (char)(0x80 | (c & 63));
        }
    }
    text[len] = 0;
    if (len) fpv_overlay_text(text);
}

HOST_API void fpvhost_overlay(const pengvin_overlay_t *s) {
    if (!ui_available() || !s || s->size < sizeof *s ||
        !(s->width > 0 && s->height > 0 && isfinite(s->width) && isfinite(s->height))) return;
    static int64_t last;
    static bool reported_error;
    int64_t now = monotonic_us();
    float dt = last ? (float)(now - last) * 1e-6f : 1.f / 60.f;
    last = now;
    pthread_mutex_lock(&g_ui_lock);
    g_width = s->width;
    g_height = s->height;
    if (!g_toggle) {
        g_toggle = g_overlay_key ? g_overlay_key : ui_settings_key();
        char key[32];
        overlay_key_name(g_toggle, key, sizeof key);
        logf_("settings: PengVIn overlay (%s)", g_toggle == FPV_KEY_F4 ? "Ctrl+4" : key);
    }
    bool focused = g_host->input.window_focused();
    if (!focused && g_focused) ui_release_inputs();
    g_focused = focused;
    ui_interactive(fpv_overlay_wants_input() != 0);
    if (g_interactive && focused) {
        ui_mouse_move(0, 0);
        ui_typing(fpv_overlay_wants_text() != 0);
        if (g_typing) ui_text();
    }
    pthread_mutex_unlock(&g_ui_lock);

    fpv_overlay_set_display(s->width, s->height, fmaxf(1.f, s->height / 1080.f));
    const fpv_draw_data *dd = fpv_overlay_render(dt);
    pthread_mutex_lock(&g_ui_lock);
    ui_interactive(fpv_overlay_wants_input() != 0);
    bool open = g_interactive;
    pthread_mutex_unlock(&g_ui_lock);
    if (open) s->rect(s->ctx, 0, 0, s->width, s->height, 0, 0, 0, 80.f / 255.f, 0);
    if (dd && dd->total_vertex_count && !ui_draw(s, dd)) {
        if (!reported_error) logf_("settings: could not allocate mesh or upload font atlas");
        reported_error = true;
        /* A missing UI must not leave all game controls blocked. */
        pthread_mutex_lock(&g_ui_lock);
        fpv_overlay_set_open(0);
        ui_interactive(false);
        pthread_mutex_unlock(&g_ui_lock);
    }
}

/* PengVIn stops dispatching callbacks before shutdown. No surface pointer is
 * retained, so remaining canvas handles belong to the compositor at teardown. */
static void ui_shutdown(void) {
    atomic_store(&g_ui_ready, false);
    clipboard_close(false);
    if (g_host) ui_interactive(false);
    free(g_vertices);
    free(g_indices);
    g_indices = NULL;
    g_index_capacity = 0;
    g_vertices = NULL;
    g_vertex_capacity = 0;
}
