/* SPDX-License-Identifier: GPL-3.0-or-later
 * Read only after Paste Rates or Ctrl+V. PengVIn's pre-GPU helper launches
 * the fixed client without inheriting graphics handles. The simulator thread
 * drains its output incrementally so a slow clipboard owner cannot stall flight. */
static struct {
    bool active;
    int output, errors;
    int64_t deadline;
    unsigned text_epoch;
    char preset[128];
    char bytes[262144];
    size_t length;
} g_paste;

/* An asynchronous Ctrl+V must not type into a different field. Only the
 * user request crosses threads. The descriptors stay on the host thread. */
static atomic_uint g_text_epoch = 1, g_text_request;
static void clipboard_cancel_text(void) {
    atomic_fetch_add(&g_text_epoch, 1);
    atomic_store(&g_text_request, 0);
}

static const char *const *clipboard_client(void) {
    static const char *const wl[] = {"/usr/bin/wl-paste", "--no-newline", "--type", "text", NULL};
    static const char *const x[] = {"/usr/bin/xclip", "-selection", "clipboard", "-out", NULL};
    static const char *const xs[] = {"/usr/bin/xsel", "--clipboard", "--output", NULL};
    if (!g_host || g_host->size < offsetof(pengvin_host_api_t, programs) + sizeof g_host->programs ||
        !g_host->programs.run) return NULL;
    if (getenv("WAYLAND_DISPLAY") && !access(wl[0], X_OK)) return wl;
    if (getenv("DISPLAY") && !access(x[0], X_OK)) return x;
    if (getenv("DISPLAY") && !access(xs[0], X_OK)) return xs;
    return NULL;
}

static bool clipboard_request_text(void) {
    if (!clipboard_client()) return false; /* retain ImGui's internal clipboard */
    atomic_store(&g_text_request, atomic_load(&g_text_epoch));
    return true;
}

/* PengVIn owns and reaps the child. We own only the two read ends. */
static void clipboard_close(bool notify_failure) {
    if (!g_paste.active) return;
    if (notify_failure && !g_paste.text_epoch)
        snprintf(g_paste_rates_status, sizeof g_paste_rates_status, "clipboard read failed");
    close(g_paste.output);
    close(g_paste.errors);
    g_paste.active = false;
    g_paste.output = g_paste.errors = -1;
    g_paste.text_epoch = 0;
    memset(g_paste.bytes, 0, g_paste.length);
    g_paste.length = 0;
}

static void clipboard_begin(unsigned text_epoch) {
    if (g_paste.active) return;
    const char *problem = "install wl-clipboard or xclip";
    const char *const *argv = clipboard_client();
    if (!argv) goto failed;
    problem = "cannot read clipboard";
    if (!text_epoch && !current_preset(g_paste.preset, sizeof g_paste.preset)) goto failed;
    pengvin_program_run_t run = {.size = sizeof run, .argv = argv, .input = -1, .extra = 0, .flags = 0};
    while (argv[run.argc]) ++run.argc;
    pengvin_program_started_t started = {.size = sizeof started, .output = -1, .errors = -1};
    if (g_host->programs.run(g_host->programs.ctx, &run, &started)) goto failed;
    if (fcntl(started.output, F_SETFL, O_NONBLOCK) || fcntl(started.errors, F_SETFL, O_NONBLOCK)) {
        if (started.output >= 0) close(started.output);
        if (started.errors >= 0) close(started.errors);
        goto failed;
    }
    g_paste.active = true;
    g_paste.output = started.output;
    g_paste.errors = started.errors;
    g_paste.text_epoch = text_epoch;
    g_paste.deadline = monotonic_us() + 2000000;
    if (!text_epoch) snprintf(g_paste_rates_status, sizeof g_paste_rates_status, "reading clipboard");
    return;
failed:
    if (!text_epoch) snprintf(g_paste_rates_status, sizeof g_paste_rates_status, "%s", problem);
}

static void ui_paste_rates(void) {
    if (!on_wing()) clipboard_begin(0);
}

static bool clipboard_poll(void) {
    unsigned epoch = atomic_exchange(&g_text_request, 0);
    if (epoch && epoch == atomic_load(&g_text_epoch)) clipboard_begin(epoch);
    if (!g_paste.active) return false;
    bool text = g_paste.text_epoch != 0;
    if (text && (g_paste.text_epoch != atomic_load(&g_text_epoch) || !g_host->input.window_focused() ||
                 !fpv_overlay_wants_text())) {
        clipboard_close(false);
        return false;
    }
    if (monotonic_us() > g_paste.deadline) goto failed;
    /* The helper supplies no exit status. Require complete output and a
     * clean stderr stream to avoid applying a partial rates export. */
    char diagnostic;
    ssize_t err = read(g_paste.errors, &diagnostic, 1);
    if (err > 0 || (err < 0 && errno != EAGAIN && errno != EINTR)) goto failed;
    size_t left = sizeof g_paste.bytes - g_paste.length;
    ssize_t n = read(g_paste.output, g_paste.bytes + g_paste.length, left);
    if (n < 0) {
        if (errno == EINTR || errno == EAGAIN) return false;
        goto failed;
    }
    if (n > 0) {
        g_paste.length += (size_t)n;
        if (g_paste.length < sizeof g_paste.bytes) return false;
        if (!text) snprintf(g_paste_rates_status, sizeof g_paste_rates_status, "clipboard too large");
        clipboard_close(false);
        return !text;
    }
    if (err < 0) return false;
    /* Dear ImGui intentionally ignores typed text while Ctrl is down. */
    if (text && (g_host->input.is_key_down(PENGVIN_VK_CONTROL) ||
                 g_host->input.is_key_down(PENGVIN_VK_LCONTROL) || g_host->input.is_key_down(PENGVIN_VK_RCONTROL)))
        return false;
    if (!g_paste.length || memchr(g_paste.bytes, 0, g_paste.length)) goto failed;
    g_paste.bytes[g_paste.length] = 0;
    if (text) {
        if (g_paste.text_epoch == atomic_load(&g_text_epoch)) fpv_overlay_text(g_paste.bytes);
    } else {
        char preset[128];
        if (!on_wing() && current_preset(preset, sizeof preset) && !strcmp(g_paste.preset, preset)) {
            ui_finish_paste(g_paste.bytes);
        } else snprintf(g_paste_rates_status, sizeof g_paste_rates_status, "aircraft changed, retry");
    }
    clipboard_close(false);
    return !text;
failed:
    clipboard_close(true);
    return !text;
}
