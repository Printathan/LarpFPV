/* SPDX-License-Identifier: GPL-3.0-or-later
 * SysV exports. The PengVIn adapter owns one host per process, starts it
 * during mod entry and joins the worker threads from its shutdown callback. */
static void *g_receiver;

static void start_analog(void) {
    int mode = setting_int("analog_gpu", 2);
    if (mode != 1 && mode != 2) return;
    char path[PATH_MAX];
    const char *name = "/libanalog.so";
    if (g_host && g_host->mod_dir.data && g_host->mod_dir.len && g_host->mod_dir.data[0] == '/') {
        size_t n = g_host->mod_dir.len;
        if (n >= sizeof path - strlen(name)) return;
        memcpy(path, g_host->mod_dir.data, n);
        strcpy(path + n, name);
    } else {
        Dl_info info;
        if (!dladdr(&g_bridge, &info) || !info.dli_fname) return;
        const char *slash = strrchr(info.dli_fname, '/');
        if (!slash) return;
        size_t n = (size_t)(slash - info.dli_fname);
        if (n >= sizeof path - strlen(name)) return;
        memcpy(path, info.dli_fname, n);
        strcpy(path + n, name);
    }
    if (path[0] != '/') return;
    g_receiver = dlopen(path, RTLD_NOW | RTLD_LOCAL);
    if (!g_receiver) {
        logf_("analog: optional receiver unavailable (%s)", dlerror());
        return;
    }
    AnalogStart start = (AnalogStart)dlsym(g_receiver, "analog_start_v2");
    if (start) analog_publish = start(logf_, mode);
    else logf_("analog: incompatible receiver, reinstall the matching libanalog.so");
}

HOST_API FpvBridge *fpvhost_start(const char *folder, const pengvin_host_api_t *host) {
    if (atomic_load(&g_stopping)) return NULL;
    if (g_bridge.magic == BRIDGE_MAGIC) return &g_bridge;
    if (host && (host->abi_version != PENGVIN_MOD_ABI_VERSION ||
                 host->size < offsetof(pengvin_host_api_t, input_ext) + sizeof host->input_ext)) return NULL;
    char path[PATH_MAX];
    if (!folder || folder[0] != '/' ||
        !join_path(g_ini, sizeof g_ini, folder, "larpfpv.ini") ||
        !join_path(g_custom_rates, sizeof g_custom_rates, folder, "custom_rates.txt") ||
        !join_path(g_toml, sizeof g_toml, folder, "larp_fpv.toml") ||
        !join_path(path, sizeof path, folder, "fpvhost.log") || !make_dirs(folder)) return NULL;
    g_log = fopen(path, "w");
    if (setting_int("local_profile", 0) == 1 ||
        fpv_shared_data_dir(g_bridge.data_dir, sizeof g_bridge.data_dir) != FPV_OK) {
        if (!join_path(g_bridge.data_dir, sizeof g_bridge.data_dir, folder, "data")) {
            logf_("cannot resolve local libfpv profile directory");
            if (g_log) fclose(g_log);
            g_log = NULL;
            return NULL;
        }
    }
    g_host = host;
    g_bridge.version = BRIDGE_VERSION;
    g_bridge.state = STATE_STARTING;
    set_message("starting");
    g_bridge.magic = BRIDGE_MAGIC;
    logf_("fpvhost " FPVHOST_VERSION " for PengVIn, bridge at %p", (void *)&g_bridge);
    start_analog();
    int e = pthread_create(&g_sim_thread, NULL, host_thread, NULL);
    if (e) {
        logf_("could not start the host thread (%s)", strerror(e));
        set_message("could not start the host thread");
        g_bridge.state = STATE_FAILED;
    } else g_sim_started = 1;
    return &g_bridge;
}

HOST_API void fpvhost_stop(void) {
    if (atomic_exchange(&g_stopping, true)) return;
    __atomic_store_n(&g_bridge.camera, 0, __ATOMIC_SEQ_CST);
    if (g_sim_started) pthread_join(g_sim_thread, NULL);
    if (g_receiver) dlclose(g_receiver);
    if (g_log) fclose(g_log);
    g_log = NULL;
    g_bridge.magic = 0;
}
