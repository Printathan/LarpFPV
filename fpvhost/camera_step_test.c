/* Exercise the host's camera correction with synthetic world and flight data. */
#include "fpvhost.c"

#define REQUIRE(expr) do { if (!(expr)) { \
    fprintf(stderr, "line %d failed: %s\n", __LINE__, #expr); exit(1); \
} } while (0)

static fpv_frame sample;
static fpv_camera out;
static unsigned checked;

static void setup(float speed, float dt, float error) {
    memset(&sample, 0, sizeof(sample));
    memset(&g_camera_step, 0, sizeof(g_camera_step));
    g_bridge.state = STATE_FLYING;
    g_bridge.view = g_bridge.overlay_open = g_parked = 0;
    g_bridge.game_alive = 1;
    g_world_us = 100000;
    g_have_world = 1;
    g_has_water = g_plane_count = 0;
    sample.flags = FPV_DRONE_ARMED;
    g_camera_step.seconds = dt;
    sample.velocity[0] = g_camera_step.velocity[0] = speed;
    sample.camera.position[0] = dt * speed + error;
    sample.camera.position[1] = .007f;
    sample.camera.forward[0] = g_camera_step.forward[0] = 1.f;
    sample.camera.up[2] = sample.camera.right[1] = 1.f;
    sample.camera.fov_y_degrees = g_camera_step.fov = 106;
}

static int apply(double now) {
    out = sample.camera;
    fpv_frame backup = sample;
    int changed = adjust_display_lens(&out, &sample, now);
    REQUIRE(!memcmp(&sample, &backup, sizeof(sample)));
    REQUIRE(!memcmp(out.forward, sample.camera.forward, sizeof(out.forward)));
    REQUIRE(!memcmp(out.right, sample.camera.right, sizeof(out.right)));
    REQUIRE(!memcmp(out.up, sample.camera.up, sizeof(out.up)));
    REQUIRE(out.fov_y_degrees == sample.camera.fov_y_degrees);
    if (!changed) REQUIRE(!memcmp(&sample.camera, &out, sizeof(out)));
    ++checked;
    return changed;
}

int main(void) {
    const float dt = 1.f / 30.f;
    for (int hz = 15; hz <= 180; hz += 15) {
        for (int sign = -1; sign <= 1; sign += 2) {
            float step = 1.f / hz;
            setup(15, step, sign * .055f);
            REQUIRE(apply(102000));
            float expected = step * 15 + sign * .055f * (1 - expf(-step / .16f));
            REQUIRE(fabsf(out.position[0] - expected) < 1e-6f);
            REQUIRE(out.position[1] == .007f && out.position[2] == 0);
            /* Re-reading a world sample must never advance a second frame. */
            float corrected = out.position[0];
            REQUIRE(apply(102500) && out.position[0] == corrected);
        }
    }
    setup(15, dt, 0);
    REQUIRE(!apply(108000));
    setup(15, dt, .075f);
    REQUIRE(apply(108000));
    REQUIRE(!apply(99999) && !apply(140000));
    setup(6, dt, .11f);
    REQUIRE(apply(108000));
    REQUIRE(fabsf(sample.camera.position[0] - out.position[0] - .048f) < 1e-6f);
    setup(60, dt, -.3f);
    REQUIRE(apply(108000));
    REQUIRE(fabsf(sample.camera.position[0] - out.position[0] + .12f) < 1e-6f);
    setup(2, dt, .03f);
    REQUIRE(!apply(108000));
    setup(15, dt, 1.5f);
    REQUIRE(!apply(108000));

#define SKIP(change) do { setup(15, dt, .05f); change; REQUIRE(!apply(108000)); } while (0)
    SKIP(g_have_world = 0);
    SKIP(g_bridge.state = STATE_PARKED);
    SKIP(g_bridge.view = 1);
    SKIP(g_bridge.game_alive = 0);
    SKIP(g_bridge.overlay_open = 1);
    SKIP(g_parked = 1);
    SKIP(sample.flags = 0);
    SKIP(sample.flags |= FPV_DRONE_TURTLE);
    SKIP(sample.impact_count = 1);
    SKIP(sample.velocity[0] = -15);
    SKIP(sample.velocity[1] = 5);
    SKIP(sample.camera.forward[0] = 0; sample.camera.forward[1] = 1);
    SKIP(sample.camera.fov_y_degrees = 90);
    SKIP(g_camera_step.last_lens[1] = NAN);
    SKIP(g_camera_step.velocity[2] = NAN);
    SKIP(g_camera_step.seconds = NAN);
    SKIP(g_camera_step.seconds = 0);
    SKIP(g_camera_step.seconds = .1f);
    SKIP(g_has_water = 1; g_water = -.15f);

    setup(15, dt, .05f);
    g_plane_count = 1;
    g_planes[0] = (WorldPlane){0};
    g_planes[0].point[0] = .70f;
    g_planes[0].normal[0] = -1;
    g_planes[0].radius = 1;
    REQUIRE(!apply(108000));
    g_planes[0].point[0] = .58f;
    REQUIRE(!apply(108000));
    clear_camera(out.position);
    REQUIRE(fabsf(out.position[0] - .51f) < .0001f);
    g_planes[0].point[1] = 10;
    REQUIRE(apply(108000)); /* outside the plane */

    /* A half-written step must never become live. */
    setup(15, dt, .05f);
    g_have_world = 0;
    g_bridge.world_seq = 1;
    g_bridge.camera_step.seconds = .074f;
    read_world();
    REQUIRE(g_camera_step.seconds == dt);
    g_bridge.world_us = 100000;
    g_bridge.plane_count = 0;
    g_bridge.world_seq = 2;
    read_world();
    REQUIRE(g_camera_step.seconds == .074f);
    g_bridge.camera_step.seconds = 0;
    g_bridge.world_seq = 4;
    read_world();
    REQUIRE(g_camera_step.seconds == 0);

    unsigned seed = 942;
    for (int n = 0; n < 30000; n++) {
        seed = seed * 1664525u + 1013904223u;
        float v = 3.f + (seed % 850) / 10.f;
        float step = 1.f / (15 + (seed >> 10) % 165);
        float error = ((int)(seed >> 24) - 127) * .0025f;
        setup(v, step, error);
        float y = sample.camera.position[1];
        apply(101000);
        REQUIRE(finite3(out.position) && out.position[1] == y && out.position[2] == 0);
        REQUIRE(fabsf(out.position[0] - sample.camera.position[0]) <= fminf(.12f, .008f * v) + .00001f);
    }
    printf("PASS %u host lens evaluations and world transport checks\n", checked);
    return 0;
}
