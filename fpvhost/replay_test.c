/* Offline, no game. Build as rates_test.c. With no arguments, records a
 * synthetic flight. Optional additional .fpvrec paths are read-only. */
#include "fpvhost.c"
#define REQUIRE(x) do { if (!(x)) { fprintf(stderr, "FAIL line %d: %s (%s)\n", __LINE__, #x, fpv_last_error()); return 1; } } while (0)

static int check_track(const char *path) {
    fpv_frame f = {.struct_size = sizeof f};
    fpv_replay_options o;
    fpv_replay_options_defaults(&o);
    o.camera = FPV_CAMERA_FPV;
    REQUIRE(fpv_replay_set_options(&o) == FPV_OK);
    fpv_replay_state state = {.struct_size = sizeof state};
    REQUIRE(fpv_drone_tick(g_drone, 0.001f, &f) == FPV_OK);
    REQUIRE(!(f.flags & (FPV_DRONE_REPLAY | FPV_DRONE_ARMED)));
    float live[3];
    memcpy(live, f.position, sizeof live);
    memcpy(g_bridge.position, live, sizeof live);
    g_bridge.prop_radius = 0.123f;
    g_bridge.speed_kmh = 713.0f;
    g_bridge.armed = 0;
    g_bridge.flags = 981;
    REQUIRE(fpv_replay_play(path) == FPV_OK);
    REQUIRE(fpv_replay_get_state(&state) == FPV_OK && state.playing && !state.ghost);
    REQUIRE(state.duration > 0.1 && state.time >= 0 && state.time < state.duration);
    double start = state.time, duration = state.duration;
    fpv_replay_set_speed(1.f);
    REQUIRE(fpv_drone_tick(g_drone, .01f, &f) == FPV_OK && present_recording(&f));
    REQUIRE(g_bridge.track.mode == REPLAY_GOGGLES && f.flags & FPV_DRONE_REPLAY);
    REQUIRE(isfinite(f.camera.position[2]) && f.prop_radius > 0);
    REQUIRE(g_bridge.track.props.prop_radius == f.prop_radius && g_bridge.track.props.prop_blades >= 2);
    float radius = f.prop_radius;
    fpv_replay_set_paused(1);
    double held = f.replay_time;
    REQUIRE(fpv_drone_tick(g_drone, .02f, &f) == FPV_OK && f.replay_time == held && f.recorded_speed == 0);
    fpv_replay_set_paused(0);
    fpv_set_paused(1);
    REQUIRE(fpv_drone_tick(g_drone, .02f, &f) == FPV_OK && f.replay_time == held);
    fpv_set_paused(0);
    fpv_replay_seek(state.duration * 0.5);
    fpv_replay_set_speed(.25f);
    REQUIRE(fpv_drone_tick(g_drone, .04f, &f) == FPV_OK && present_recording(&f));
    REQUIRE(fabs(f.replay_time - state.duration * 0.5 - .01) < .0001);
    o.camera = FPV_CAMERA_FREE;
    REQUIRE(fpv_replay_set_options(&o) == FPV_OK);
    REQUIRE(fpv_drone_tick(g_drone, .01f, &f) == FPV_OK && present_recording(&f));
    REQUIRE(g_bridge.track.mode == REPLAY_FREE && (f.flags & FPV_DRONE_OSD_DISABLED));
    REQUIRE(finite3(g_bridge.track.lens) && finite3(g_bridge.track.at));
    REQUIRE(g_bridge.track.props.prop_radius == radius);
    fpv_replay_seek(state.duration);
    REQUIRE(fpv_drone_tick(g_drone, .02f, &f) == FPV_OK && present_recording(&f));
    REQUIRE(fpv_replay_get_state(&state) == FPV_OK && state.paused && state.time == state.duration);
    REQUIRE(g_bridge.flags == 981 && !g_bridge.armed && g_bridge.speed_kmh == 713.f);
    REQUIRE(g_bridge.prop_radius == .123f && !memcmp(live, g_bridge.position, sizeof live));
    fpv_replay_set_paused(0);
    REQUIRE(fpv_replay_get_state(&state) == FPV_OK && !state.paused && fabs(state.time - start) < .0001);
    fpv_replay_stop();
    REQUIRE(fpv_drone_tick(g_drone, .001f, &f) == FPV_OK && !present_recording(&f));
    REQUIRE(!g_bridge.track.mode && !fpv_is_paused() && !memcmp(live, f.position, sizeof live));
    /* The upstream API must reject a second drone even when Play is available. */
    REQUIRE(fpv_replay_ghost(path) == FPV_ERROR_BUSY);
    REQUIRE(fpv_replay_get_state(&state) == FPV_OK && !state.playing);
    REQUIRE(fpv_drone_tick(g_drone, .001f, &f) == FPV_OK && !f.ghost.active);
    REQUIRE(!present_recording(&f) && !g_bridge.track.mode);
    retire_track();
    REQUIRE(fpv_replay_get_state(&state) == FPV_OK && !state.playing && !g_bridge.track.mode);
    REQUIRE(fpv_replay_play(path) == FPV_ERROR_BUSY);
    fpv_replay_set_available(1);
    REQUIRE(fpv_replay_play(path) == FPV_OK);
    REQUIRE(fpv_drone_tick(g_drone, .01f, &f) == FPV_OK && present_recording(&f));
    park();
    REQUIRE(g_parked && !g_bridge.track.mode && fpv_replay_get_state(&state) == FPV_OK && !state.playing);
    REQUIRE(fpv_replay_play(path) == FPV_ERROR_BUSY);
    resume();
    REQUIRE(!g_parked);
    printf("PASS %.2fs, %.2fmm, goggles/free, seek, end, pause, restart, live isolation, park\n", duration, radius*1000);
    return 0;
}

int main(int argc,char **argv) {
    char data[128];
    snprintf(data, sizeof data, "replay-test-%lu-%llu", (unsigned long)GetCurrentProcessId(), (unsigned long long)GetTickCount64());
    fpv_global_config cfg;
    fpv_global_config_defaults(&cfg);
    cfg.data_dir = data;
    cfg.host_name = "larp-fpv";
    cfg.coords.right = FPV_AXIS_POS_X;
    cfg.coords.forward = FPV_AXIS_POS_Y;
    cfg.coords.up = FPV_AXIS_POS_Z;
    cfg.coords.units_per_meter = 1;
    cfg.flags = FPV_INIT_NO_DEVICE_INPUT | FPV_INIT_NO_CONFIGURATOR | FPV_INIT_NO_PLAYBACK | FPV_INIT_VIDEO_FEED;
    cfg.timing = FPV_TIMING_MANUAL;
    cfg.sim_rate_hz = 1000;
    REQUIRE(fpv_global_init(&cfg) == FPV_OK);
    fpv_sim_set_options(FPV_SIM_NO_DAMAGE | FPV_SIM_NO_BATTERY_DRAIN);
    fpv_drone_desc desc;
    fpv_drone_desc_defaults(&desc);
    desc.position[2] = 20;
    desc.preset = "freestyler-5";
    REQUIRE(fpv_drone_create(&desc,&g_drone) == FPV_OK);
    REQUIRE(fpv_replay_play(NULL) == FPV_ERROR_BUSY);
    fpv_replay_set_available(1);
    float rc[FPV_CHANNEL_COUNT] = {0};
    rc[2] = -1;
    for (int i = 4; i < FPV_CHANNEL_COUNT; ++i) rc[i] = -1;
    fpv_frame f = {.struct_size = sizeof f};
    for (int i = 0; i < 6500; ++i) {
        if (i == 800) rc[4] = 1;
        if (i == 1100) rc[2] = .08f;
        if (i == 3800) rc[2] = rc[4] = -1;
        fpv_input_set_channels(rc, FPV_CHANNEL_COUNT);
        REQUIRE(fpv_step(.001f) == FPV_OK);
        REQUIRE(fpv_drone_tick(g_drone,.001f,&f) == FPV_OK);
        if (i == 1200) REQUIRE((f.flags & FPV_DRONE_ARMED) && fpv_replay_play(NULL) == FPV_ERROR_BUSY);
    }
    REQUIRE(!(f.flags & FPV_DRONE_ARMED) && fpv_recording_count() == 1);
    REQUIRE(check_track(NULL) == 0);
    for (int i = 1; i < argc; i++) REQUIRE(check_track(argv[i]) == 0);
    fpv_input_clear_channels();
    for (int i = 0; i < 2400; ++i) {
        if (i == 1000) rc[4] = 1;
        fpv_input_set_channels(rc, FPV_CHANNEL_COUNT);
        REQUIRE(fpv_step(.001f) == FPV_OK);
        REQUIRE(fpv_drone_tick(g_drone, .001f, &f) == FPV_OK);
        REQUIRE(!present_recording(&f) && !g_bridge.track.mode && !f.ghost.active);
    }
    REQUIRE(f.flags & FPV_DRONE_ARMED);
    REQUIRE(fpv_replay_play(NULL) == FPV_ERROR_BUSY);
    REQUIRE(fpv_replay_ghost(NULL) == FPV_ERROR_BUSY);
    REQUIRE(fpv_drone_delete(g_drone) == FPV_OK);
    fpv_frame sample = {.prop_radius = .064f, .velocity = {0, 17, 0}};
    g_plane_count = 1;
    g_planes[0] = (WorldPlane){.normal={0,-1,0},.point={0,1,0},.radius=.25f};
    REQUIRE(approaching_surface(&sample));
    g_planes[0].velocity[1] = 17;
    REQUIRE(!approaching_surface(&sample));
    g_planes[0].velocity[1] = 0;
    g_planes[0].point[0] = 3;
    REQUIRE(!approaching_surface(&sample));
    puts("PASS playback only, live sticks, playback lock, pre-impact guard, moving surface");
    fpv_global_terminate();
    return 0;
}
