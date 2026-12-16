/* Included by fpvhost.c. The thread already owns the coherent world snapshot.
 * No separate clock, additional camera writer or reads of traffic entities.
 *
 * Script tick k sees the lens used on draw k-1. A frame later the camera and
 * traffic will have travelled for the interval reported on tick k. Use that
 * distance along the flight path, allowing a bounded return to the live lens.
 * Recompute from the SAME anchor on every host pass until the next snapshot.
 * Integrating on every host pass would advance a whole frame at 1 kHz. */

static int lens_near_surface(const float pos[3], float reach) {
    if (g_has_water && pos[2] <= g_water + reach) return 1;
    for (uint32_t i = 0; i < g_plane_count; ++i) {
        const WorldPlane *p = &g_planes[i];
        float d[3] = {pos[0] - p->point[0], pos[1] - p->point[1], pos[2] - p->point[2]};
        float h = dot3(d, p->normal);
        if (fabsf(h) > reach) continue;
        float radius = p->radius + reach;
        if (dot3(d, d) - h*h <= radius*radius) return 1;
    }
    return 0;
}

static int adjust_display_lens(fpv_camera *display, const fpv_frame *frame, double now_us) {
    const CameraStep *s = &g_camera_step;
    const float dt = s->seconds;
    if (!(dt >= 0.005f && dt < 0.080f) || !g_have_world || !g_world_us ||
        now_us < (double)g_world_us || now_us - (double)g_world_us > dt * 1e6 ||
        !g_bridge.game_alive || g_bridge.view || (g_bridge.overlay_open & 1) ||
        g_bridge.state != STATE_FLYING || g_parked || !(frame->flags & FPV_DRONE_ARMED) ||
        (frame->flags & FPV_DRONE_TURTLE) || frame->impact_count) return 0;

    /* Keep the current lens during discontinuities, hard turns and camera changes.
     * Only the projection onto the direction of travel is ever corrected. */
    const float *v = s->velocity;
    float *pos = display->position;
    if (!finite3(pos) || !finite3(s->last_lens) || !finite3(v) || !finite3(frame->velocity) ||
        !(dot3(s->forward, display->forward) >= 0.98f) ||
        !(fabsf(s->fov - display->fov_y_degrees) < 0.1f)) return 0;
    float vv = dot3(v, v);
    if (!(vv > 9.0f && vv < 8100.0f)) return 0;
    float speed = sqrtf(vv);
    float delta_v[3], error[3];
    for (int i = 0; i < 3; ++i) {
        delta_v[i] = frame->velocity[i] - v[i];
        error[i] = (pos[i] - s->last_lens[i]) - dt * v[i];
    }
    float limit = fmaxf(0.16f, speed * 0.018f);
    if (dot3(delta_v, delta_v) > fmaxf(2.25f, vv * 0.04f) ||
        !(dot3(error, error) < limit * limit)) return 0;

    /* At most 8 ms of travel or 12 cm. Bypass the adjustment wherever it
     * could interfere with the normal camera clearance pass, which runs last. */
    float cap = fminf(0.12f, speed * 0.008f);
    if (lens_near_surface(pos, CAMERA_CLEARANCE + cap + 0.02f)) return 0;
    float shift = dot3(error, v) / speed * expf(-dt / 0.16f);
    shift = fminf(cap, fmaxf(-cap, shift));
    if (fabsf(shift) < 0.0001f) return 0;
    float scale = shift / speed;
    for (int i = 0; i < 3; ++i) pos[i] -= scale * v[i];
    return 1;
}
