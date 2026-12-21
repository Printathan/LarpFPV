/* A recording can drive the lens, OSD and one visual entity. Its pose never
 * goes into the live bridge pose, raycast surface cache or contact handlers. */
enum { REPLAY_NONE, REPLAY_GOGGLES, REPLAY_FREE };

static void publish_track(const ReplayTrack *r) {
    if (!r->mode && !g_bridge.track.mode) return;
    if (g_bridge.track.mode != r->mode)
        logf_("recorded view %u -> %u (0 live, 1 goggles, 2 free), radius %.1f mm",
              g_bridge.track.mode, r->mode, r->props.prop_radius * 1000.f);
    InterlockedIncrement(&g_bridge.track_seq);
    MemoryBarrier();
    g_bridge.track = *r;
    MemoryBarrier();
    InterlockedIncrement(&g_bridge.track_seq);
}

static void retire_track(void) {
    g_wait_for_world = 0;
    fpv_replay_set_available(0);
    publish_track(&(ReplayTrack){0});
}

/* Publish only spectator frames. The camera can move across the map while
 * the live aircraft, world probes and flight controls remain isolated. */
static int present_recording(const fpv_frame *f) {
    if (!(f->flags & FPV_DRONE_REPLAY)) {
        if (g_bridge.track.mode) publish_track(&(ReplayTrack){0});
        return 0;
    }
    const int free_camera = f->camera_kind == FPV_CAMERA_FREE;
    ReplayTrack r = {0};
    r.mode = free_camera ? REPLAY_FREE : REPLAY_GOGGLES;
    r.flags = f->flags;
    r.rate = f->recorded_speed;
    memcpy(r.at, f->position, sizeof r.at);
    memcpy(r.rotation, f->rotation, sizeof r.rotation);
    memcpy(r.lens, f->camera.position, sizeof r.lens);
    r.whoop = !strcmp(f->recorded_preset, "betafpv-air65-ii") ? 1u :
              !strcmp(f->recorded_preset, "betafpv-meteor75-pro") ? 2u : 0u;
    r.speed = f->speed_kmh;
    r.volts = f->battery.cell_voltage;
    r.altitude = f->altitude;
    if (f->prop_radius > 0) project_props(f, &f->camera, &r.props);
    publish_track(&r);
    // Recorded sleigh FPV uses the same game-tick camera as live flight.
    if (free_camera || !(f->flags & FPV_DRONE_SANTA_SLEIGH)) write_camera(&f->camera);
    publish_osd(f);
    int gpu = analog_publish && send_analog(free_camera ? NULL : f);
    publish_signal(f, gpu);
    g_bridge.video_noise = (free_camera || gpu || g_opt[O_SIGNAL_LOSS]) ? 0.f : f->video.noise;
    return 1;
}
