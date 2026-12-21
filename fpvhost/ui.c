/* ui.c: libfpv's own settings window (F4), shown over the game. Included by fpvhost.c.
 *
 * libfpv builds its window with Dear ImGui and hands back plain triangles (fpv_overlay_render).
 * The game's own renderer is out of our reach, so we draw them ourselves, in software, into a
 * transparent layered window that sits exactly over the game's picture and belongs to the game
 * window (it stays above it and goes with it). While the window is open it takes the mouse and
 * keyboard; the in-game mod keeps the controller and the game's controls from the character
 * meanwhile (bridge `overlay_open`). While closed it only shows libfpv's hints, click-through.
 *
 * On PengVIn the host supplies the input events and a GPU mesh renderer directly
 * (linux/overlay.h). Both platforms share all actions and rates handling.
 */
#ifdef _WIN32
#include <windowsx.h>
#endif

/* Host buttons in the window's Fly tab: the options only this mod has (the look of the video,
 * the OSD style, ...). Their ids are UI_ACTION_BASE + the option (O_*). */
#define UI_ACTION_BASE 0x100u
/* The radio-only switch (g_radio_only), which is not one of the O_* options. */
#define UI_ACTION_RADIO_ONLY 0x200u
/* Imports Betaflight CLI rate/expo commands from the clipboard into custom_rates.txt. */
#define UI_ACTION_PASTE_RATES 0x201u

static volatile LONG g_refresh_actions; /* the host thread owns labels and rate status */
#ifdef _WIN32
typedef struct UiTexture {
    uint64_t id;
    uint32_t revision, w, h;
    uint8_t *rgba; /* premultiplied */
} UiTexture;

typedef struct UiVertex {
    float x, y, u, v;
    float r, g, b, a; /* straight, 0..1 */
} UiVertex;

static UiTexture g_tex[2];
static HWND g_ui, g_game;
static int g_ui_w, g_ui_h;
static uint32_t *g_px;     /* BGRA, premultiplied, top-down */
static HBITMAP g_dib;
static HDC g_dc;
static int g_ui_interactive;
static int g_ui_settings_key = FPV_KEY_F4;

static const UiTexture *ui_texture(uint64_t id) {
    UiTexture *t = id == FPV_TEXTURE_OSD_FONT ? &g_tex[1] : &g_tex[0];
    fpv_texture info;
    memset(&info, 0, sizeof info);
    if (fpv_texture_get(id, &info) != FPV_OK || !info.rgba || !info.width || !info.height) return NULL;
    if (t->rgba && t->id == id && t->revision == info.revision && t->w == info.width && t->h == info.height) return t;
    size_t n = (size_t)info.width * info.height;
    uint8_t *p = (uint8_t *)realloc(t->rgba, n * 4);
    if (!p) return NULL;
    for (size_t i = 0; i < n; i++) {
        const uint8_t *s = info.rgba + i * 4;
        uint32_t a = s[3];
        p[i * 4 + 0] = (uint8_t)((s[0] * a + 127) / 255);
        p[i * 4 + 1] = (uint8_t)((s[1] * a + 127) / 255);
        p[i * 4 + 2] = (uint8_t)((s[2] * a + 127) / 255);
        p[i * 4 + 3] = (uint8_t)a;
    }
    t->rgba = p;
    t->id = id;
    t->revision = info.revision;
    t->w = info.width;
    t->h = info.height;
    return t;
}

/* Bilinear, premultiplied, 0..1. */
static void ui_sample(const UiTexture *t, float u, float v, float out[4]) {
    float fx = u * (float)t->w - 0.5f, fy = v * (float)t->h - 0.5f;
    int x0 = (int)floorf(fx), y0 = (int)floorf(fy);
    float ax = fx - (float)x0, ay = fy - (float)y0;
    int x1 = x0 + 1, y1 = y0 + 1, w = (int)t->w, h = (int)t->h;
    x0 = x0 < 0 ? 0 : x0 >= w ? w - 1 : x0;
    x1 = x1 < 0 ? 0 : x1 >= w ? w - 1 : x1;
    y0 = y0 < 0 ? 0 : y0 >= h ? h - 1 : y0;
    y1 = y1 < 0 ? 0 : y1 >= h ? h - 1 : y1;
    const uint8_t *p00 = t->rgba + ((size_t)y0 * w + x0) * 4, *p10 = t->rgba + ((size_t)y0 * w + x1) * 4;
    const uint8_t *p01 = t->rgba + ((size_t)y1 * w + x0) * 4, *p11 = t->rgba + ((size_t)y1 * w + x1) * 4;
    for (int c = 0; c < 4; c++) {
        float top = p00[c] + (p10[c] - p00[c]) * ax, bottom = p01[c] + (p11[c] - p01[c]) * ax;
        out[c] = (top + (bottom - top) * ay) * (1.0f / 255.0f);
    }
}

static inline void ui_blend(uint32_t *d, float r, float g, float b, float a) {
    if (a <= 0.0f) return;
    uint32_t px = *d;
    float k = 1.0f - a;
    float db = (float)(px & 0xFF), dg = (float)((px >> 8) & 0xFF), dr = (float)((px >> 16) & 0xFF),
          da = (float)(px >> 24);
    int ob = (int)(b * 255.0f + db * k + 0.5f), og = (int)(g * 255.0f + dg * k + 0.5f),
        orr = (int)(r * 255.0f + dr * k + 0.5f), oa = (int)(a * 255.0f + da * k + 0.5f);
    if (ob > 255) ob = 255;
    if (og > 255) og = 255;
    if (orr > 255) orr = 255;
    if (oa > 255) oa = 255;
    *d = (uint32_t)ob | (uint32_t)og << 8 | (uint32_t)orr << 16 | (uint32_t)oa << 24;
}

/* Whether a pixel exactly on this edge belongs to the triangle: one side's rule, so an edge two
 * triangles share is filled once (they run along it in opposite directions). */
static inline int ui_edge_owns(const UiVertex *p0, const UiVertex *p1) {
    float dy = p1->y - p0->y, dx = p1->x - p0->x;
    return dy > 0.0f || (dy == 0.0f && dx < 0.0f);
}

static inline float ui_edge(const UiVertex *p0, const UiVertex *p1, float px, float py) {
    return (p1->x - p0->x) * (py - p0->y) - (p1->y - p0->y) * (px - p0->x);
}

static void ui_triangle(const UiVertex *a, const UiVertex *b, const UiVertex *c, const UiTexture *t, int cx0, int cy0,
                        int cx1, int cy1) {
    float area = ui_edge(a, b, c->x, c->y);
    if (fabsf(area) < 1e-6f) return;
    if (area < 0.0f) {
        const UiVertex *s = b;
        b = c;
        c = s;
        area = -area;
    }
    float minx = fminf(a->x, fminf(b->x, c->x)), maxx = fmaxf(a->x, fmaxf(b->x, c->x));
    float miny = fminf(a->y, fminf(b->y, c->y)), maxy = fmaxf(a->y, fmaxf(b->y, c->y));
    int x0 = (int)floorf(minx), x1 = (int)ceilf(maxx), y0 = (int)floorf(miny), y1 = (int)ceilf(maxy);
    if (x0 < cx0) x0 = cx0;
    if (y0 < cy0) y0 = cy0;
    if (x1 > cx1) x1 = cx1;
    if (y1 > cy1) y1 = cy1;
    if (x0 >= x1 || y0 >= y1) return;
    int own0 = ui_edge_owns(b, c), own1 = ui_edge_owns(c, a), own2 = ui_edge_owns(a, b);
    /* Solid: one colour, one texel (ImGui's fills use the atlas' white pixel). */
    int solid = a->u == b->u && a->u == c->u && a->v == b->v && a->v == c->v && a->r == b->r && a->r == c->r &&
                a->g == b->g && a->g == c->g && a->b == b->b && a->b == c->b && a->a == b->a && a->a == c->a;
    float s[4] = {1, 1, 1, 1};
    if (solid && t) ui_sample(t, a->u, a->v, s);
    float inv = 1.0f / area;
    for (int y = y0; y < y1; y++) {
        float py = (float)y + 0.5f;
        uint32_t *row = g_px + (size_t)y * g_ui_w;
        for (int x = x0; x < x1; x++) {
            float px = (float)x + 0.5f;
            float w0 = ui_edge(b, c, px, py), w1 = ui_edge(c, a, px, py), w2 = ui_edge(a, b, px, py);
            if (w0 < 0.0f || w1 < 0.0f || w2 < 0.0f) continue;
            if ((w0 == 0.0f && !own0) || (w1 == 0.0f && !own1) || (w2 == 0.0f && !own2)) continue;
            if (solid) {
                float al = s[3] * a->a;
                ui_blend(row + x, s[0] * a->r * a->a, s[1] * a->g * a->a, s[2] * a->b * a->a, al);
                continue;
            }
            float l0 = w0 * inv, l1 = w1 * inv, l2 = w2 * inv;
            float r = l0 * a->r + l1 * b->r + l2 * c->r, g = l0 * a->g + l1 * b->g + l2 * c->g;
            float bl = l0 * a->b + l1 * b->b + l2 * c->b, al = l0 * a->a + l1 * b->a + l2 * c->a;
            float tx[4] = {1, 1, 1, 1};
            if (t) ui_sample(t, l0 * a->u + l1 * b->u + l2 * c->u, l0 * a->v + l1 * b->v + l2 * c->v, tx);
            ui_blend(row + x, tx[0] * r * al, tx[1] * g * al, tx[2] * bl * al, tx[3] * al);
        }
    }
}

static void ui_vertex(const fpv_draw_vertex *s, UiVertex *d) {
    d->x = s->pos[0];
    d->y = s->pos[1];
    d->u = s->uv[0];
    d->v = s->uv[1];
    d->r = (float)(s->color & 0xFF) * (1.0f / 255.0f);
    d->g = (float)((s->color >> 8) & 0xFF) * (1.0f / 255.0f);
    d->b = (float)((s->color >> 16) & 0xFF) * (1.0f / 255.0f);
    d->a = (float)(s->color >> 24) * (1.0f / 255.0f);
}

static void ui_draw(const fpv_draw_data *dd) {
    for (uint32_t l = 0; l < dd->list_count; l++) {
        const fpv_draw_list *list = &dd->lists[l];
        for (uint32_t ci = 0; ci < list->command_count; ci++) {
            const fpv_draw_cmd *cmd = &list->commands[ci];
            const UiTexture *t = cmd->texture_id ? ui_texture(cmd->texture_id) : NULL;
            int cx0 = (int)floorf(cmd->clip_rect[0]), cy0 = (int)floorf(cmd->clip_rect[1]);
            int cx1 = (int)ceilf(cmd->clip_rect[2]), cy1 = (int)ceilf(cmd->clip_rect[3]);
            if (cx0 < 0) cx0 = 0;
            if (cy0 < 0) cy0 = 0;
            if (cx1 > g_ui_w) cx1 = g_ui_w;
            if (cy1 > g_ui_h) cy1 = g_ui_h;
            if (cx0 >= cx1 || cy0 >= cy1) continue;
            for (uint32_t i = 0; i + 2 < cmd->index_count; i += 3) {
                uint32_t at = cmd->index_offset + i;
                if (at + 2 >= list->index_count) break;
                uint32_t i0 = list->indices[at] + cmd->vertex_offset, i1 = list->indices[at + 1] + cmd->vertex_offset,
                         i2 = list->indices[at + 2] + cmd->vertex_offset;
                if (i0 >= list->vertex_count || i1 >= list->vertex_count || i2 >= list->vertex_count) continue;
                UiVertex v0, v1, v2;
                ui_vertex(&list->vertices[i0], &v0);
                ui_vertex(&list->vertices[i1], &v1);
                ui_vertex(&list->vertices[i2], &v2);
                ui_triangle(&v0, &v1, &v2, t, cx0, cy0, cx1, cy1);
            }
        }
    }
}

static int ui_buffer(int w, int h) {
    if (g_px && w == g_ui_w && h == g_ui_h) return 1;
    if (g_dib) {
        DeleteObject(g_dib);
        g_dib = NULL;
        g_px = NULL;
    }
    if (!g_dc) g_dc = CreateCompatibleDC(NULL);
    BITMAPINFO bi;
    memset(&bi, 0, sizeof bi);
    bi.bmiHeader.biSize = sizeof bi.bmiHeader;
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = -h; /* top-down */
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB;
    void *bits = NULL;
    g_dib = CreateDIBSection(g_dc, &bi, DIB_RGB_COLORS, &bits, NULL, 0);
    if (!g_dib || !bits) {
        logf_("settings window: no %dx%d buffer", w, h);
        g_dib = NULL;
        return 0;
    }
    SelectObject(g_dc, g_dib);
    g_px = (uint32_t *)bits;
    g_ui_w = w;
    g_ui_h = h;
    return 1;
}

static int ui_key_from_vk(WPARAM vk, LPARAM lp) {
    int ext = (lp >> 24) & 1;
    if ((vk >= 'A' && vk <= 'Z') || (vk >= '0' && vk <= '9')) return (int)vk;
    if (vk >= VK_F1 && vk <= VK_F12) return FPV_KEY_F1 + (int)(vk - VK_F1);
    switch (vk) {
    case VK_TAB: return FPV_KEY_TAB;
    case VK_RETURN: return FPV_KEY_ENTER;
    case VK_ESCAPE: return FPV_KEY_ESCAPE;
    case VK_SPACE: return FPV_KEY_SPACE;
    case VK_LEFT: return FPV_KEY_LEFT;
    case VK_RIGHT: return FPV_KEY_RIGHT;
    case VK_UP: return FPV_KEY_UP;
    case VK_DOWN: return FPV_KEY_DOWN;
    case VK_PRIOR: return FPV_KEY_PAGE_UP;
    case VK_NEXT: return FPV_KEY_PAGE_DOWN;
    case VK_HOME: return FPV_KEY_HOME;
    case VK_END: return FPV_KEY_END;
    case VK_INSERT: return FPV_KEY_INSERT;
    case VK_DELETE: return FPV_KEY_DELETE;
    case VK_BACK: return FPV_KEY_BACKSPACE;
    case VK_SHIFT: return MapVirtualKeyW((UINT)((lp >> 16) & 0xFF), MAPVK_VSC_TO_VK_EX) == VK_RSHIFT ? FPV_KEY_RSHIFT : FPV_KEY_LSHIFT;
    case VK_CONTROL: return ext ? FPV_KEY_RCTRL : FPV_KEY_LCTRL;
    case VK_MENU: return ext ? FPV_KEY_RALT : FPV_KEY_LALT;
    default: return 0;
    }
}

static int ui_vk_from_key(int key) {
    if ((key >= 'A' && key <= 'Z') || (key >= '0' && key <= '9')) return key;
    if (key >= FPV_KEY_F1 && key <= FPV_KEY_F12) return VK_F1 + (key - FPV_KEY_F1);
    switch (key) {
    case FPV_KEY_TAB: return VK_TAB;
    case FPV_KEY_ENTER: return VK_RETURN;
    case FPV_KEY_ESCAPE: return VK_ESCAPE;
    case FPV_KEY_SPACE: return VK_SPACE;
    case FPV_KEY_LEFT: return VK_LEFT;
    case FPV_KEY_RIGHT: return VK_RIGHT;
    case FPV_KEY_UP: return VK_UP;
    case FPV_KEY_DOWN: return VK_DOWN;
    case FPV_KEY_PAGE_UP: return VK_PRIOR;
    case FPV_KEY_PAGE_DOWN: return VK_NEXT;
    case FPV_KEY_HOME: return VK_HOME;
    case FPV_KEY_END: return VK_END;
    case FPV_KEY_INSERT: return VK_INSERT;
    case FPV_KEY_DELETE: return VK_DELETE;
    case FPV_KEY_BACKSPACE: return VK_BACK;
    default: return 0;
    }
}

static LRESULT CALLBACK ui_proc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    switch (msg) {
    case WM_MOUSEMOVE:
        fpv_overlay_mouse_move((float)GET_X_LPARAM(lp), (float)GET_Y_LPARAM(lp));
        return 0;
    case WM_LBUTTONDOWN: case WM_RBUTTONDOWN: case WM_MBUTTONDOWN:
        SetCapture(h);
        fpv_overlay_mouse_button(msg == WM_LBUTTONDOWN ? 0 : msg == WM_RBUTTONDOWN ? 1 : 2, 1);
        return 0;
    case WM_LBUTTONUP: case WM_RBUTTONUP: case WM_MBUTTONUP:
        ReleaseCapture();
        fpv_overlay_mouse_button(msg == WM_LBUTTONUP ? 0 : msg == WM_RBUTTONUP ? 1 : 2, 0);
        return 0;
    case WM_MOUSEWHEEL:
        fpv_overlay_mouse_wheel(0.0f, (float)GET_WHEEL_DELTA_WPARAM(wp) / (float)WHEEL_DELTA);
        return 0;
    case WM_MOUSEHWHEEL:
        fpv_overlay_mouse_wheel((float)GET_WHEEL_DELTA_WPARAM(wp) / (float)WHEEL_DELTA, 0.0f);
        return 0;
    case WM_KEYDOWN: case WM_SYSKEYDOWN: case WM_KEYUP: case WM_SYSKEYUP: {
        int down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        int key = ui_key_from_vk(wp, lp);
        if (key == FPV_KEY_F2 || key == FPV_KEY_F3) return 0;
        /* A held toggle key or Esc repeats: only its first press toggles. */
        if (down && (lp & (1 << 30)) &&
            ((wp >= VK_F1 && wp <= VK_F12) || wp == VK_ESCAPE || key == g_ui_settings_key))
            return 0;
        if (key) fpv_input_key(key, down);
        if (wp == VK_F4 && (msg == WM_SYSKEYDOWN)) break; /* Alt+F4: WM_CLOSE below */
        return 0;
    }
    case WM_CHAR: {
        if (wp < 32 || wp == 127) return 0; /* Enter, Tab, Backspace... come as keys */
        static WCHAR high;
        WCHAR w[3] = {0};
        if (wp >= 0xD800 && wp <= 0xDBFF) {
            high = (WCHAR)wp;
            return 0;
        }
        if (wp >= 0xDC00 && wp <= 0xDFFF && high) {
            w[0] = high;
            w[1] = (WCHAR)wp;
            high = 0;
        } else {
            w[0] = (WCHAR)wp;
        }
        char u[8];
        int n = WideCharToMultiByte(CP_UTF8, 0, w, -1, u, sizeof u, NULL, NULL);
        if (n > 0) fpv_overlay_text(u);
        return 0;
    }
    case WM_KILLFOCUS:
        /* Keys held while the focus leaves never come up here. */
        fpv_input_key(FPV_KEY_LSHIFT, 0);
        fpv_input_key(FPV_KEY_RSHIFT, 0);
        fpv_input_key(FPV_KEY_LCTRL, 0);
        fpv_input_key(FPV_KEY_RCTRL, 0);
        fpv_input_key(FPV_KEY_LALT, 0);
        fpv_input_key(FPV_KEY_RALT, 0);
        return 0;
    case WM_SETCURSOR:
        SetCursor(NULL); /* libfpv draws its own cursor */
        return TRUE;
    case WM_MOUSEACTIVATE:
        return g_ui_interactive ? MA_ACTIVATE : MA_NOACTIVATE;
    case WM_CLOSE:
        fpv_overlay_set_open(0);
        return 0;
    }
    return DefWindowProcW(h, msg, wp, lp);
}

typedef struct UiFind {
    HWND best;
    LONG area;
} UiFind;

/* A window the game could draw into: a visible, unowned top-level window of this process that
 * takes input (not ours, not a click-through overlay or tool window, such as a translator's own
 * overlay). */
static int ui_game_candidate(HWND h) {
    DWORD pid = 0;
    if (!h) return 0;
    GetWindowThreadProcessId(h, &pid);
    if (pid != GetCurrentProcessId() || h == g_ui || !IsWindowVisible(h) || GetWindow(h, GW_OWNER)) return 0;
    LONG_PTR ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
    return !(ex & (WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE));
}

static void ui_log_window(const char *what, HWND h) {
    wchar_t cls[64] = L"", title[64] = L"";
    RECT r = {0, 0, 0, 0};
    GetClassNameW(h, cls, 64);
    GetWindowTextW(h, title, 64);
    GetClientRect(h, &r);
    logf_("settings window: %s %p, class \"%ls\", title \"%ls\", %ldx%ld, ex style %#lx", what, (void *)h, cls, title,
          (long)(r.right - r.left), (long)(r.bottom - r.top), (unsigned long)GetWindowLongPtrW(h, GWL_EXSTYLE));
}

static BOOL CALLBACK ui_find_game(HWND h, LPARAM lp) {
    UiFind *f = (UiFind *)lp;
    if (!ui_game_candidate(h)) return TRUE;
    RECT r;
    if (!GetClientRect(h, &r)) return TRUE;
    LONG area = (r.right - r.left) * (r.bottom - r.top);
    if (area > f->area) {
        f->area = area;
        f->best = h;
    }
    return TRUE;
}

static void ui_set_interactive(int on) {
    if (on == g_ui_interactive) return;
    g_ui_interactive = on;
    LONG_PTR ex = GetWindowLongPtrW(g_ui, GWL_EXSTYLE);
    if (on) ex &= ~(LONG_PTR)(WS_EX_TRANSPARENT | WS_EX_NOACTIVATE);
    else ex |= WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
    SetWindowLongPtrW(g_ui, GWL_EXSTYLE, ex);
}

#endif

/* The labels of the host buttons, with the options' current values. */
static void ui_publish_actions(void) {
    static const int rows[] = {O_RATES, O_VIDEO, O_ASPECT, O_OSD, O_PROPS, O_SIGNAL_LOSS, O_TONE, O_PHYSICS,
                               O_PILOT_GEAR, O_NPC_REACTIONS, O_WAR_MODE};
    const int wing = on_wing();
    for (size_t k = 0; k < sizeof rows / sizeof rows[0]; k++) {
        int i = rows[k];
        if (wing && (i == O_RATES || i == O_PROPS || i == O_PHYSICS || i == O_WAR_MODE)) {
            fpv_overlay_set_action(UI_ACTION_BASE + (uint32_t)i, NULL);
            if (i == O_RATES) fpv_overlay_set_action(UI_ACTION_PASTE_RATES, NULL);
            continue;
        }
        char text[64], label[112];
        opt_text(i, text, sizeof text);
        if (wing && i == O_OSD && g_opt[O_OSD] == 0) snprintf(text, sizeof text, "Wing");
        snprintf(label, sizeof label, "%s: %s", OPTS[i].label, text);
        fpv_overlay_set_action(UI_ACTION_BASE + (uint32_t)i, label);
        if (i == O_RATES) {
            char paste_label[128];
            if (g_paste_rates_status[0])
                snprintf(paste_label, sizeof paste_label, "Paste Betaflight CLI rates (clipboard) (%s)", g_paste_rates_status);
            else
                snprintf(paste_label, sizeof paste_label, "Paste Betaflight CLI rates (clipboard)");
            fpv_overlay_set_action(UI_ACTION_PASTE_RATES, paste_label);
        }
    }
    fpv_overlay_set_action(UI_ACTION_RADIO_ONLY, g_radio_only ? "Gamepad while flying: Ignored (radio only)"
                                                              : "Gamepad while flying: Flies if no radio is set up");
}

#ifdef _WIN32
static char *ui_read_clipboard_utf8(void) {
    int opened = 0;
    for (int attempt = 0; attempt < 3; attempt++) {
        if (OpenClipboard(NULL)) { opened = 1; break; }
        Sleep(5);
    }
    if (!opened) {
        logf_("custom rates: could not open the clipboard (%lu)", GetLastError());
        return NULL;
    }
    char *text = NULL;
    HANDLE h = GetClipboardData(CF_UNICODETEXT);
    if (h) {
        const wchar_t *w = (const wchar_t *)GlobalLock(h);
        if (w) {
            size_t capacity = GlobalSize(h) / sizeof *w;
            size_t limit = capacity < 262144 ? capacity : 262144;
            int need = wmemchr(w, 0, limit) ? WideCharToMultiByte(CP_UTF8, 0, w, -1, NULL, 0, NULL, NULL) : 0;
            if (need > 0 && need <= 262144) {
                text = (char *)malloc((size_t)need);
                if (text) WideCharToMultiByte(CP_UTF8, 0, w, -1, text, need, NULL, NULL);
            }
            GlobalUnlock(h);
        }
    } else if ((h = GetClipboardData(CF_TEXT)) != NULL) {
        const char *s = (const char *)GlobalLock(h);
        if (s) {
            size_t capacity = GlobalSize(h);
            size_t limit = capacity < 262144 ? capacity : 262144;
            size_t len = strnlen(s, limit);
            if (len < limit) {
                text = (char *)malloc(len + 1);
                if (text) memcpy(text, s, len + 1);
            }
            GlobalUnlock(h);
        }
    }
    CloseClipboard();
    return text;
}
#endif

/* Stage the file beside its destination. A failed or busy CLI must never
 * discard the previous import or select Custom. */
static const char *import_rates(const char *raw, int *applied) {
    *applied = 0;
    if (!raw || !*raw) return "clipboard empty or too large";
    char clean[4096];
    int lines = fpvhost_sanitize_rates(raw, clean, sizeof clean);
    if (!lines) return "invalid rates or profile (0-3)";

#ifdef _WIN32
    DWORD attrs = GetFileAttributesW(g_custom_rates);
    if (attrs != INVALID_FILE_ATTRIBUTES && (attrs & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_READONLY)))
        return "cannot replace rates file";
    wchar_t tmp[MAX_PATH * 2 + 32];
    swprintf(tmp, MAX_PATH * 2 + 32, L"%ls.%lu.tmp", g_custom_rates, GetCurrentProcessId());
    FILE *f = _wfopen(tmp, L"wb");
    if (!f) return "cannot stage rates file";
#else
    struct stat attrs;
    if (!lstat(g_custom_rates, &attrs) &&
        (!S_ISREG(attrs.st_mode) || !(attrs.st_mode & 0222) || access(g_custom_rates, W_OK)))
        return "cannot replace rates file";
    char tmp[sizeof g_custom_rates + 16];
    snprintf(tmp, sizeof tmp, "%s.XXXXXX", g_custom_rates);
    int fd = mkstemp(tmp);
    if (fd < 0) return "cannot stage rates file";
    FILE *f = fdopen(fd, "wb");
    if (!f) {
        close(fd);
        unlink(tmp);
        return "cannot stage rates file";
    }
#endif
    int written = fputs(clean, f) >= 0 && fputc('\n', f) != EOF;
#ifndef _WIN32
    if (fflush(f) || fsync(fd)) written = 0;
#endif
    if (fclose(f)) written = 0;
    const char *error = written ? write_rates(clean) : "rates file write failed";
#ifdef _WIN32
    if (!error && !MoveFileExW(tmp, g_custom_rates, MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH))
#else
    if (!error && rename(tmp, g_custom_rates))
#endif
        error = "quad updated, file replacement failed";
    if (error) {
#ifdef _WIN32
        DeleteFileW(tmp);
#else
        unlink(tmp);
#endif
        return error;
    }
    g_pending &= ~(1u << O_RATES);
    g_saved_rates = g_opt[O_RATES] = RATES_CUSTOM;
    save_settings();
    publish_menu();
    *applied = lines;
    logf_("custom rates: saved %d rate line(s) from clipboard to custom_rates.txt", lines);
    return NULL;
}

static void ui_finish_paste(const char *raw) {
    int lines;
    const char *error = import_rates(raw, &lines);
    if (error) {
        logf_("custom rates: %s", error);
        snprintf(g_paste_rates_status, sizeof g_paste_rates_status, "%s", error);
    } else {
        snprintf(g_paste_rates_status, sizeof g_paste_rates_status, "applied %d line%s", lines, lines == 1 ? "" : "s");
    }
}

#ifdef _WIN32
static void ui_paste_rates(void) {
    char *raw = ui_read_clipboard_utf8();
    ui_finish_paste(raw);
    free(raw);
}
#else
#include "linux/clipboard.h"
#endif

/* Host thread: the clicks on our buttons. */
static void ui_poll_actions(void) {
#ifndef _WIN32
    if (clipboard_poll()) ui_publish_actions();
#endif
    if (InterlockedExchange(&g_refresh_actions, 0)) {
        g_paste_rates_status[0] = 0;
        ui_publish_actions();
    }
    uint32_t id;
    while ((id = fpv_overlay_poll_action()) != 0) {
        if (id == UI_ACTION_PASTE_RATES) {
            ui_paste_rates();
            ui_publish_actions();
            continue;
        }
        if (id == UI_ACTION_RADIO_ONLY) {
            g_radio_only = !g_radio_only;
            apply_radio_only();
            save_settings();
            ui_publish_actions();
            continue;
        }
        if (id < UI_ACTION_BASE || id >= UI_ACTION_BASE + O_COUNT) continue;
        int i = (int)(id - UI_ACTION_BASE);
        if (i == O_RATES) g_paste_rates_status[0] = 0;
        change_option(i, 1);
        ui_publish_actions();
    }
}

/* libfpv's settings toggle key from its settings.json (libfpv has no getter for it):
 * when it is F1, the settings key wins over the mod's F1 outside view. */
static int ui_settings_key(void) {
    int fallback = g_overlay_key ? g_overlay_key : FPV_KEY_F4;
    char text[32];
    if (!read_lib_setting("\"overlayToggleKey\"", text, sizeof text)) return fallback;
    int key = fpvhost_parse_overlay_key(text);
    if (key) return key;
    /* Also recover an unsupported binding from an older shared profile. */
    fpv_overlay_set_toggle_key(fallback);
    return fallback;
}

#ifdef _WIN32
static DWORD WINAPI ui_thread(void *arg) {
    (void)arg;
    while (g_bridge.state == STATE_STARTING) Sleep(100);
    if (g_bridge.state == STATE_FAILED) return 0;
    WNDCLASSEXW wc;
    memset(&wc, 0, sizeof wc);
    wc.cbSize = sizeof wc;
    wc.lpfnWndProc = ui_proc;
    wc.hInstance = GetModuleHandleW(NULL);
    wc.lpszClassName = L"LarpFPVSettings";
    if (!RegisterClassExW(&wc)) {
        logf_("settings window: RegisterClass failed (%lu)", GetLastError());
        return 0;
    }
    typedef UINT(WINAPI * GetDpiForWindowFn)(HWND);
    GetDpiForWindowFn dpi_for = (GetDpiForWindowFn)(void *)GetProcAddress(GetModuleHandleW(L"user32.dll"), "GetDpiForWindow");
    LARGE_INTEGER freq, last, now;
    QueryPerformanceFrequency(&freq);
    QueryPerformanceCounter(&last);
    ULONGLONG next_find = 0, game_since = 0;
    int held_open = 0;
    unsigned fkeys_was = 0;
    int skey_was = 0;
    int was_open = 0, shown = 0;
    int settings_key = g_overlay_key ? g_overlay_key : ui_settings_key(); /* read again when the window closes */
    g_ui_settings_key = settings_key;
    int f1_settings = settings_key == FPV_KEY_F1;
    char key_name[32];
    overlay_key_name(settings_key, key_name, sizeof key_name);
    logf_("settings window: libfpv's own (%s)", key_name);
    for (;;) {
        MSG m;
        while (PeekMessageW(&m, NULL, 0, 0, PM_REMOVE)) {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        ULONGLONG t = GetTickCount64();
        if (t >= next_find || !IsWindow(g_game)) {
            UiFind f = {NULL, 0};
            /* The game's window is the one in front, when that is one of ours: Vodka 0.5.5 has a
             * second big window, and taking the largest picked that one, so F4 never counted as
             * pressed in the game. Otherwise the largest. */
            HWND front = GetForegroundWindow();
            if (ui_game_candidate(front)) f.best = front;
            else EnumWindows(ui_find_game, (LPARAM)&f);
            if (f.best && f.best != g_game) {
                g_game = f.best;
                ui_log_window("over the game window", g_game);
                if (g_ui) SetWindowLongPtrW(g_ui, GWLP_HWNDPARENT, (LONG_PTR)g_game);
            } else if (!f.best && g_game && !IsWindow(g_game)) {
                g_game = NULL;
            }
            next_find = t + (ui_game_candidate(front) && front == g_game ? 1000 : 250);
        }
        /* Not before the game runs: libfpv opens the window by itself for a radio it has no setup
         * for, and opened while the game was still loading it turned the game window white. Such
         * an early open is held and done once the game has run for 10 s (its scripts start
         * about 5 s before the loading screen ends). */
        if (g_bridge.game_alive && !game_since) game_since = t;
        int game_ready = game_since && t - game_since >= 10000;
        if (!g_game || !game_ready) {
            if (fpv_overlay_is_open()) {
                fpv_overlay_set_open(0);
                if (!held_open) logf_("settings window: held until the game is running");
                held_open = 1;
            }
            MsgWaitForMultipleObjects(0, NULL, FALSE, 100, QS_ALLINPUT);
            continue;
        }
        if (held_open) {
            held_open = 0;
            fpv_overlay_set_open(1);
        }
        if (!g_ui) {
            g_ui = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
                                   wc.lpszClassName, L"LarpFPV settings", WS_POPUP, 0, 0, 1, 1, g_game, NULL,
                                   wc.hInstance, NULL);
            if (!g_ui) {
                logf_("settings window: CreateWindow failed (%lu)", GetLastError());
                return 0;
            }
            g_ui_interactive = 0;
        }
        HWND fg = GetForegroundWindow();
        /* Its key in the game opens it: libfpv toggles on its own key (F4 here, the player may
         * pick another in the window), so each F-key press goes to libfpv, except F1, F2 and F3,
         * the mod's flight keys (F1 only while it is not libfpv's key). In our window libfpv gets
         * the keys from the messages above.
         * Not with Alt held: Alt+F4 closes the game and must not open the window on the way. */
        int alt = GetAsyncKeyState(VK_MENU) < 0;
        for (int k = 0; k < 12; k++) {
            int down = GetAsyncKeyState(VK_F1 + k) < 0;
            int fk = FPV_KEY_F1 + k;
            int mine = (fk == FPV_KEY_F1 && !f1_settings) || fk == FPV_KEY_F2 || fk == FPV_KEY_F3;
            if (down && !(fkeys_was >> k & 1) && fg == g_game && !mine && !alt) {
                fpv_input_key(fk, 1);
                fpv_input_key(fk, 0);
            }
            fkeys_was = down ? fkeys_was | 1u << k : fkeys_was & ~(1u << k);
        }
        if (settings_key < FPV_KEY_F1 || settings_key > FPV_KEY_F12) {
            int svk = ui_vk_from_key(settings_key);
            int sdown = svk ? GetAsyncKeyState(svk) < 0 : 0;
            if (sdown && !skey_was && fg == g_game && !alt) {
                fpv_input_key(settings_key, 1);
                fpv_input_key(settings_key, 0);
            }
            skey_was = sdown;
        } else {
            skey_was = 0;
        }

        int open = fpv_overlay_is_open();
        if (open != was_open) {
            was_open = open;
            logf_("settings window %s", open ? "opened" : "closed");
            ui_set_interactive(open);
            if (open) {
                InterlockedExchange(&g_refresh_actions, 1);
            } else {
                settings_key = ui_settings_key();
                g_ui_settings_key = settings_key;
                f1_settings = settings_key == FPV_KEY_F1;
                if (GetForegroundWindow() == g_ui) SetForegroundWindow(g_game);
            }
        }
        InterlockedExchange((volatile LONG *)&g_bridge.overlay_open, open | f1_settings << 1);

        RECT r;
        POINT at = {0, 0};
        int w = 0, h = 0;
        if (!IsIconic(g_game) && GetClientRect(g_game, &r) && ClientToScreen(g_game, &at)) {
            w = r.right - r.left;
            h = r.bottom - r.top;
        }
        QueryPerformanceCounter(&now);
        float dt = (float)(now.QuadPart - last.QuadPart) / (float)freq.QuadPart;
        last = now;
        const fpv_draw_data *dd = NULL;
        int in_front = fg == g_game || fg == g_ui;
        if (w > 0 && h > 0) {
            float scale = dpi_for ? (float)dpi_for(g_game) / 96.0f : 1.0f;
            fpv_overlay_set_display((float)w, (float)h, scale > 0.0f ? scale : 1.0f);
            dd = fpv_overlay_render(dt);
        }
        int show = w > 0 && h > 0 && (open || (in_front && dd && dd->total_vertex_count > 0));
        if (show && ui_buffer(w, h)) {
            /* Open: the game dimmed a little behind the window, and every pixel takes the clicks. */
            uint32_t back = open ? 0x50000000u : 0u;
            for (size_t i = 0, n = (size_t)w * h; i < n; i++) g_px[i] = back;
            if (dd) ui_draw(dd);
            POINT src = {0, 0};
            SIZE size = {w, h};
            BLENDFUNCTION bf = {AC_SRC_OVER, 0, 255, AC_SRC_ALPHA};
            UpdateLayeredWindow(g_ui, NULL, &at, &size, g_dc, &src, 0, &bf, ULW_ALPHA);
            if (!shown) {
                ShowWindow(g_ui, SW_SHOWNOACTIVATE);
                shown = 1;
            }
            if (open && GetForegroundWindow() != g_ui && fg == g_game) {
                SetForegroundWindow(g_ui);
                SetFocus(g_ui);
            }
        } else if (shown) {
            ShowWindow(g_ui, SW_HIDE);
            shown = 0;
        }
        MsgWaitForMultipleObjects(0, NULL, FALSE, open ? 16 : 33, QS_ALLINPUT);
    }
}

static void start_ui(void) {
    HANDLE t = CreateThread(NULL, 0, ui_thread, NULL, 0, NULL);
    if (t) CloseHandle(t);
}
#else
#include "linux/overlay.h"
#endif
