// Offline self-check of zdr_spawn.cpp's config reader, step/failure flow and geometry (no game, no VISE host).
// `SELFTEST=1 ./build.sh` builds it as an .exe and runs it under wine: it writes its own zdr-spawn.txt (and a hub
// JSON) beside the exe, reads them back, prints "selftest OK" or aborts on the first mismatch.
#include "zdr_spawn.cpp"

#include <cassert>

static void VISE_CALL print_log(void*, vise_log_level_t, vise_str_view_t m) { std::printf("%.*s\n", (int)m.len, m.data); }
static void write(const char* file, const char* text) {
    char path[MAX_PATH];
    assert(beside(file, path));
    FILE* f = std::fopen(path, "wb");
    std::fputs(text, f);
    std::fclose(f);
}
static bool close(float a, float b) { return std::fabs(a - b) < 1e-4f; }

int main() {
    vise_host_api_v1 host{};
    host.size = sizeof(host), host.abi_major = VISE_ABI_MAJOR, host.abi_minor = VISE_ABI_MINOR, host.log = &print_log;
    g.host = &host;
    // a hubs file for a four-propeller model (key order gltf, game, spin; hubs sorted BL BR FL FR)
    write("hubs.json", R"({"hubs": {"BL": {"gltf": [-1, 0, 2], "game": [-0.03, -0.03, 0.01], "spin": "cw"},
 "BR": {"gltf": [1, 0, 2], "game": [0.03, -0.03, 0.01], "spin": "ccw"},
 "FL": {"gltf": [-1, 0, -2], "game": [-0.03, 0.03, 0.01], "spin": "ccw"},
 "FR": {"gltf": [1, 0, -2], "game": [0.03, 0.03, 0.01], "spin": "cw"}}})");
    write("zdr-spawn.txt", "\xEF\xBB\xBF" "fpv_gate_01a\r\n# comment\n\n  mint_skateboards_dsp_01a 0 0.5 -0.25  \n"
          "bad name!\nhalf_offset 1 2\ntoo_many 1 2 3 4\nlast_one\t-1 0 0\n"
          "at 1 2 3 90\nfreeze 0\nfreeze\nfreeze 1 2\ntp 1 2\n"
          "spin body prop 0.1,0.2,0.3;1,2,3,-1;4,5,6;7,8,9,1 2.5 10\nspin body prop_cw,prop_ccw hubs.json 1 10 0.3\n"
          "spin body prop 1,2,3;4,5,6 1\nfollow fpv_whoop_b 0 1.5 -0.2 10 orbit:3:45\nfollow w 0 1 0 5\n"
          "follow w 0 1 0 5 line:2:90\nfollow w 0 1 0 5 spiral:2\nfollow w 0 1 0 0.5\ncollide fpv_gate_b\n"
          "wait 2.5\nwait\nshot gate-front\nshot\nwhere\nwhere now\ncam 1 2 3 -30\ncam 1 2 3 -30 90\nsolo\nat 4 5 6 0 ground\nat 4 5 6 0 up\ntp 4 5 6 0 ground\n");
    read_config();
    // models: 3 spawn, 5 + 5 spin, 3 follow, 1 collide, 1 solo
    assert(g.nm == 18);
    assert(g.ns == 16);
    assert(g.s[0].op == Op::spawn && g.s[0].first == 0 && g.s[0].count == 3);
    assert(!std::strcmp(g.m[0].name, "fpv_gate_01a") && g.m[0].off[1] == 0.0f);
    assert(!std::strcmp(g.m[1].name, "mint_skateboards_dsp_01a") && g.m[1].off[1] == 0.5f && g.m[1].off[2] == -0.25f);
    assert(!std::strcmp(g.m[2].name, "last_one") && g.m[2].off[0] == -1.0f && g.m[2].step == 0);
    assert(g.s[1].op == Op::at && g.s[1].v[2] == 3.0f && close(g.s[1].v[3], kPi / 2) && g.s[1].count == 0);
    assert(g.s[2].op == Op::freeze && g.s[2].v[0] == 0.0f && g.s[3].op == Op::freeze && g.s[3].v[0] == 1.0f);
    const Step& sp = g.s[4];
    assert(sp.op == Op::spin && sp.first == 3 && sp.count == 5 && sp.v[0] == 2.5f && sp.v[1] == 10.0f);
    assert(sp.hub[0][2] == 0.3f && sp.hub[0][3] == 1.0f && sp.hub[1][3] == -1.0f && sp.hub[3][0] == 7.0f);
    assert(!std::strcmp(g.m[3].name, "body") && !std::strcmp(g.m[7].name, "prop") && g.m[7].step == 4);
    const Step& sj = g.s[5];
    assert(sj.op == Op::spin && sj.v[1] == 10.0f && sj.v[2] == 0.3f && sj.hub[0][0] == -0.03f && sj.hub[0][3] == -1.0f &&
           sj.hub[1][3] == 1.0f && sj.hub[2][1] == 0.03f && sj.hub[3][3] == -1.0f);
    // one blade model per spin direction: BL cw, BR ccw, FL ccw, FR cw
    assert(!std::strcmp(g.m[9].name, "prop_cw") && !std::strcmp(g.m[10].name, "prop_ccw") &&
           !std::strcmp(g.m[11].name, "prop_ccw") && !std::strcmp(g.m[12].name, "prop_cw"));
    assert(g.s[6].op == Op::follow && g.s[6].path == 'o' && g.s[6].p[0] == 3.0f && g.s[6].p[1] == 45.0f &&
           g.s[6].v[1] == 1.5f && g.s[6].v[3] == 10.0f && !std::strcmp(g.m[g.s[6].first].name, "fpv_whoop_b"));
    assert(g.s[7].op == Op::follow && g.s[7].path == 0 && g.s[8].path == 'l' && g.s[8].p[0] == 2.0f && g.s[8].p[1] == 90.0f);
    assert(g.s[9].op == Op::collide && !std::strcmp(g.m[g.s[9].first].name, "fpv_gate_b"));
    assert(g.s[10].op == Op::wait && g.s[10].v[0] == 2.5f);
    assert(g.s[11].op == Op::shot && !std::strcmp(g.s[11].tag, "gate-front"));
    assert(g.s[12].op == Op::where);
    assert(g.s[13].op == Op::cam && g.s[13].v[2] == 3.0f && close(g.s[13].v[3], -kPi / 6) && close(g.s[13].v[4], kPi / 2));
    assert(g.s[14].op == Op::spawn && g.s[14].count == 1 && !std::strcmp(g.m[17].name, "solo"));  // after a directive
    assert(g.s[15].op == Op::at && g.s[15].v[4] == 1.0f && g.s[15].v[2] == 6.0f && g.s[1].v[4] == 0.0f);
    std::puts("parse OK");

    // hub on a body facing west (heading +90 deg): body right is +y, forward is -x
    const float hb[3] = {0.1f, 0.2f, 0.3f};
    const vise::Vec3 hw = hub_world({10, 20, 5}, kPi / 2, hb, 10);
    assert(close(hw.x, 8) && close(hw.y, 21) && close(hw.z, 8));

    // hub list errors
    float h[4][4];
    assert(!parse_hubs("1,2,3;4,5,6;7,8,9", h) && !parse_hubs("1,2,3;4,5,6;7,8,9;1,2,3;", h) &&
           !parse_hubs("nope.json", h) && parse_hubs("1,2,3;4,5,6;7,8,9;1,2,3", h) && h[3][3] == 1.0f);

    // geometry: an orthonormal basis; the orbit camera looks at the centre and starts behind it
    vise::Vec3 r, f, u;
    basis({0.3f, 0, 1.1f}, r, f, u);
    auto dot = [](vise::Vec3 a, vise::Vec3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; };
    assert(close(dot(r, f), 0) && close(dot(r, u), 0) && close(dot(f, u), 0) && close(dot(u, u), 1) && u.z > 0);
    Step so{};
    so.path = 'o', so.p[0] = 3, so.p[1] = 90;
    Follow fo{};
    fo.centre = {10, 20, 5}, fo.yaw0 = 0.7f;
    for (double t : {0.0, 1.0, 1.5, 3.0}) {
        vise::Vec3 pos, rot;
        cam_path(so, fo, t, pos, rot);
        basis(rot, r, f, u);
        const vise::Vec3 to{fo.centre.x - pos.x, fo.centre.y - pos.y, 0};
        assert(close(std::hypot(to.x, to.y), 3) && close(dot(f, to), 3));
        if (t <= kStill) assert(close(rot.z, fo.yaw0));
    }
    so.path = 'l', so.p[0] = 2, so.p[1] = 0;
    vise::Vec3 p0, p1, rot;
    cam_path(so, fo, kStill, p0, rot), cam_path(so, fo, kStill + 1, p1, rot);
    assert(close(std::hypot(p1.x - p0.x, p1.y - p0.y), 2) && close(p1.z, p0.z));
    so.p[1] = 90;  // straight up, still looking level
    cam_path(so, fo, kStill, p0, rot), cam_path(so, fo, kStill + 1, p1, rot);
    assert(close(p1.z - p0.z, 2) && close(std::hypot(p1.x - p0.x, p1.y - p0.y), 0) && close(rot.x, 0));

    // deviation: reference = the first two samples' mean (0,0); the rest at distances 3 and 5
    const float smp[4][2] = {{1, 0}, {-1, 0}, {3, 0}, {0, 5}};
    float mean, mx, sd;
    dev_stats(smp, 2, 4, mean, mx, sd);
    assert(close(mean, 4) && close(mx, 5) && close(sd, 1));

    // flow: model 0 of the spawn step fails, the next model runs; the step's last failure returns to the step
    g.si = 0, g.cur = 0, g.st = St::load;
    model_fail("test");
    assert(g.cur == 1 && g.st == St::check);
    g.cur = 2;
    model_fail("test2");
    assert(g.st == St::step && !std::strcmp(g.first_fail, "fpv_gate_01a: test"));
    // steps without natives: at, freeze, wait, shot
    g.si = 1, g.phase = false;
    step(1000);
    assert(g.abs && g.anchor.y == 2.0f && g.si == 2 && g.st == St::step);
    step(1000), step(1000);
    assert(g.freeze && g.si == 4);
    g.si = 10, step(1000);
    assert(g.st == St::hold && g.hold_until == 3500);
    g.si = 11, step(1000);
    assert(g.st == St::hold && g.hold_until == 1000 + kShotHoldMs);
    // past the last step with nothing created: the FAIL line names the first failure
    g.si = g.ns, g.created = 0, g.st = St::step;
    step(1000);
    assert(g.st == St::done);
    std::puts("selftest OK");
    return 0;
}
