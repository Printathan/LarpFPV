/* Offline integration test. Build like fpvhost.c as an executable, replacing
 * -shared with this source file. Each run creates a fresh private profile. */
#include "libfpv.h"

/* Exercise the real CLI except when simulating an open Configurator or
 * a firmware rejection returned with FPV_OK. */
static int busy, reject;
static fpv_result test_cli(const char *cmd, char **out) {
    if (busy) return FPV_ERROR_BUSY;
    return fpv_cli_exec(reject ? "set roll_expo = 500" : cmd, out);
}
#define fpv_cli_exec test_cli
#include "fpvhost.c"
#undef fpv_cli_exec

#define REQUIRE(c) do { if (!(c)) { fprintf(stderr, "FAIL line %d: %s\n", __LINE__, #c); exit(1); } } while (0)

static void select_quad(const char *quad) {
    REQUIRE(fpv_drone_set_preset(g_drone, quad) == FPV_OK);
    sync_preset_rates();
    REQUIRE(g_active_preset_known && !strcmp(g_active_preset, quad));
}

static int expo(void) {
    char *out = NULL;
    int val = -1;
    REQUIRE(fpv_cli_exec("get roll_expo", &out) == FPV_OK);
    REQUIRE(out && sscanf(out, "roll_expo = %d", &val) == 1);
    fpv_free(out);
    return val;
}

static void select_rates(int choice) {
    change_option(O_RATES, choice - g_opt[O_RATES]);
    g_pending_at = 0;
    apply_pending();
    REQUIRE(g_opt[O_RATES] == choice);
}

static void check_saved(int choice) {
    REQUIRE(g_opt[O_RATES] == choice);
    REQUIRE(GetPrivateProfileIntW(L"settings", L"rates", 99, g_ini) == (UINT)choice);
    FILE *f = _wfopen(g_custom_rates, L"rb");
    char saved[128] = {0};
    REQUIRE(f && fread(saved, 1, sizeof saved, f) == strlen("set roll_expo = 29\n"));
    fclose(f);
    REQUIRE(!strcmp(saved, "set roll_expo = 29\n"));
}

int main(void) {
    wchar_t cwd[MAX_PATH], profile[MAX_PATH];
    DWORD n = GetCurrentDirectoryW(MAX_PATH, cwd);
    REQUIRE(n && n < MAX_PATH - 48);
    swprintf(profile, MAX_PATH, L"%ls\\rates-test-%lu-%llu", cwd, GetCurrentProcessId(), GetTickCount64());
    REQUIRE(CreateDirectoryW(profile, NULL));
    REQUIRE(WideCharToMultiByte(CP_UTF8, 0, profile, -1, g_bridge.data_dir, sizeof g_bridge.data_dir, NULL, NULL));
    swprintf(g_ini, MAX_PATH * 2, L"%ls\\larpfpv.ini", profile);
    swprintf(g_custom_rates, MAX_PATH * 2, L"%ls\\custom_rates.txt", profile);
    fpv_global_config cfg;
    fpv_global_config_defaults(&cfg);
    cfg.data_dir = g_bridge.data_dir;
    cfg.flags = FPV_INIT_NO_DEVICE_INPUT | FPV_INIT_NO_CONFIGURATOR | FPV_INIT_NO_LENS_DISTORTION;
    REQUIRE(fpv_global_init(&cfg) == FPV_OK);
    REQUIRE(fpv_drone_create(NULL, &g_drone) == FPV_OK);
    load_settings();

    const char *air = "betafpv-air65-ii", *five = "freestyler-5";
    select_quad(air);
    REQUIRE(!write_rates("set roll_expo = 17"));
    select_quad(five);
    REQUIRE(!write_rates("set roll_expo = 23"));
    select_quad(air);
    REQUIRE(expo() == 17);
    select_quad(five);
    REQUIRE(expo() == 23);
    select_rates(4); /* Racing */
    REQUIRE(expo() == 40);
    select_quad(air);
    REQUIRE(expo() == 17 && g_opt[O_RATES] == 0);
    select_quad(five);
    REQUIRE(expo() == 40);

    /* A switch within the 1.2-second selection delay must cancel the write. */
    change_option(O_RATES, 4);
    select_quad(air);
    g_pending_at = 0;
    apply_pending();
    REQUIRE(expo() == 17 && g_opt[O_RATES] == 0);
    int lines;
    REQUIRE(!import_rates("defaults\nset roll_expo = 29\nsave", &lines) && lines == 1);
    check_saved(RATES_CUSTOM);
    REQUIRE(expo() == 29);
    select_quad(five);
    REQUIRE(expo() == 29);
    REQUIRE(!write_rates("set roll_expo = 31"));
    change_option(O_RATES, 1); /* Custom -> Keep current, no debounce */
    REQUIRE(!g_opt[O_RATES] && !(g_pending & (1u << O_RATES)));
    select_quad(air);
    REQUIRE(expo() == 29);
    select_quad(five);
    REQUIRE(expo() == 31);

    REQUIRE(import_rates("set roll_expo = 12\nset yaw_expo = 500", &lines) && lines == 0);
    check_saved(0);
    busy = 1;
    REQUIRE(import_rates("set roll_expo = 34", &lines) && lines == 0);
    check_saved(0);
    change_option(O_RATES, RATES_CUSTOM);
    g_pending_at = 0;
    apply_pending();
    check_saved(0);
    busy = 0;
    reject = 1;
    REQUIRE(import_rates("set roll_expo = 35", &lines) && lines == 0);
    reject = 0;
    check_saved(0);
    REQUIRE(expo() == 31);
    REQUIRE(SetFileAttributesW(g_custom_rates, FILE_ATTRIBUTE_READONLY));
    REQUIRE(import_rates("set roll_expo = 32", &lines) && lines == 0);
    REQUIRE(SetFileAttributesW(g_custom_rates, FILE_ATTRIBUTE_NORMAL));
    check_saved(0);
    REQUIRE(expo() == 31);
    REQUIRE(WritePrivateProfileStringW(L"settings", L"overlay_key", L"F11", g_ini));
    apply_ini_overlay_key();
    REQUIRE(fpv_drone_delete(g_drone) == FPV_OK);
    fpv_global_terminate();
    REQUIRE(fpv_global_init(&cfg) == FPV_OK);
    REQUIRE(ui_settings_key() == FPV_KEY_F11);
    fpv_overlay_set_open(0);
    fpv_input_key(FPV_KEY_F11, 1);
    fpv_input_key(FPV_KEY_F11, 0);
    REQUIRE(fpv_overlay_is_open());
    fpv_overlay_set_open(0);
    REQUIRE(fpv_drone_create(NULL, &g_drone) == FPV_OK);
    load_settings();
    check_saved(0);
    select_quad(five);
    REQUIRE(expo() == 31);
    select_quad(air);
    REQUIRE(expo() == 29);
    REQUIRE(fpv_drone_delete(g_drone) == FPV_OK);
    fpv_global_terminate();
    puts("PASS: per-quad rates, delayed switch, Custom, invalid, busy and rejected imports");
    return 0;
}
