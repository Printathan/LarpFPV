// SPDX-License-Identifier: GPL-3.0-or-later
// Exercise the same C ABI and static archive the host links.
#include "inav.h"

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <vector>

namespace {
constexpr float dt = .002f;
struct Output { float left, right, power; };

void check(bool ok, const char *what) {
    if (!ok) {
        std::fprintf(stderr, "INAV test failure: %s\n", what);
        std::exit(1);
    }
}

Output step(float roll = 0, float pitch = 0, float throttle = 0,
            float p = 0, float q = 0, float airspeed = 18, float delta = dt) {
    Output out{};
    inav_step(delta, roll, pitch, throttle, p, q, airspeed, &out.left, &out.right, &out.power);
    return out;
}

bool matches(Output x, Output y) {
    return x.left == y.left && x.right == y.right && x.power == y.power;
}

Output settled(float roll, float pitch, float p = 0, float q = 0, int ticks = 100) {
    inav_reset();
    Output out{};
    for (int i = 0; i < ticks; ++i) out = step(roll, pitch, .5f, p, q);
    return out;
}

void check_controls() {
    check(matches(step(1, 1, 1), {}), "start with no controller");
    inav_reset();
    check(matches(step(), {}), "neutral");
    check(matches(step(0, 0, .5f), {0, 0, .5f}), "half power without deflection");
    check(matches(step(0, 0, 2), {0, 0, 1}), "maximum throttle clamp");
    check(matches(step(.002f, -.002f, -1), {}), "stick deadband and motor cut");

    // TBS profile 1, stationary gyro. These are pulse deltas after the INAV
    // rate loop, servo rule integer arithmetic, filtering and mirroring.
    check(matches(settled(1, 0), {-.464f, .464f, .5f}), "right roll");
    check(matches(settled(-1, 0), {.464f, -.464f, .5f}), "left roll");
    check(matches(settled(0, 1), {.324f, .324f, .5f}), "nose up");
    check(matches(settled(0, -1), {-.324f, -.324f, .5f}), "nose down");
    check(matches(settled(1, 1), {-.140f, .788f, .5f}), "combined roll and pitch");
    check(matches(settled(2, 2), settled(1, 1)), "stick clamp");
    check(settled(.5f, 0).right < .20f, "30 percent expo");

    const Output roll = settled(0, 0, 1, 0);
    const Output pitch = settled(0, 0, 0, 1);
    check(roll.left > .045f && roll.right < -.045f, "roll gyro sign and units");
    check(pitch.left < -.04f && pitch.right < -.04f, "pitch gyro sign and units");
    check(settled(0, 0, 1, 0, 500).left > roll.left + .04f, "integrated roll error");
    check(settled(0, 0, 0, 1, 500).left < pitch.left - .04f, "integrated pitch error");
    check(matches(settled(0, 0, 100, 100), {.2f, -1, .5f}), "negative mixer saturation");
    check(matches(settled(0, 0, 100, -100), {1, -.2f, .5f}), "positive mixer saturation");

    inav_reset();
    check(matches(step(1), {}), "hold neutral until first servo pulse");
    const Output second = step(1);
    check(second.right > 0 && second.right < .1f, "servo filtering");
    check(matches(second, step(1)), "330 Hz output hold on 500 Hz clock");
}

void check_modes() {
    auto sample = [](int manual, int roll, int pitch, int expo, float x, float y, float p=0, float q=0) {
        inav_reset();
        inav_controls(manual,roll,pitch,expo);
        Output out{};
        for (int i=0; i<300; ++i) out=step(x,y,.45f,p,q);
        return out;
    };
    const auto roll=sample(1,100,100,0,1,0);
    const auto pitch=sample(1,100,100,0,0,1);
    check(roll.left<-.78f && roll.right>.78f,"manual roll");
    check(pitch.left>.58f && pitch.right>.58f,"manual pitch");
    check(matches(sample(1,100,100,0,0,0,4,-2), {0,0,.45f}), "manual ignores gyro");
    auto half=sample(1,50,50,0,1,0);
    check(std::abs(half.right-roll.right/2)<.005,"manual throws");
    check(sample(0,30,12,30,.6f,0).right>sample(0,12,12,30,.6f,0).right,"Acro roll rate");
    check(sample(0,18,24,30,0,.6f).left>sample(0,18,10,30,0,.6f).left,"Acro pitch rate");
    check(sample(0,18,12,70,.5f,0).right<sample(0,18,12,0,.5f,0).right,"Acro expo");
    check(sample(1,100,100,70,.5f,0).right<sample(1,100,100,0,.5f,0).right,"manual expo");
    inav_controls(0,18,12,30);
    for(int i=0;i<300;++i) half=step(0,0,.45f,2,0);
    check(half.left>.08f,"return to rate stabilization");
}

void check_restarts() {
    constexpr int count = 12000;
    std::vector<Output> trace(count);
    for (int pass = 0; pass < 2; ++pass) {
        inav_reset();
        for (int i = 0; i < count; ++i) {
            if (pass && i == 313) {
                check(matches(step(1, 1, 1, 0, 0, 18, 0), {}), "reject zero step");
                check(matches(step(1, 1, 1, 0, NAN), {}), "reject invalid rate");
                check(matches(step(1, 1, 1, INFINITY), {}), "reject infinite rate");
            }
            const Output out = step(std::sin(.01f * i), std::cos(.013f * i), (i % 1001) * .001f,
                                    6 * std::sin(.032f * i), 4 * std::cos(.025f * i), i % 43);
            check(std::abs(out.left) <= 1 && std::abs(out.right) <= 1 &&
                  out.power >= 0 && out.power <= 1, "bounded finite output");
            if (pass) check(matches(out, trace[i]), "repeatable trace across reset and invalid steps");
            else trace[i] = out;
        }
    }
}

void measure() {
    using Clock = std::chrono::steady_clock;
    std::vector<long long> samples(50000);
    inav_reset();
    for (auto &ns : samples) {
        const auto start = Clock::now();
        step(.4f, -.2f, .67f, .7f, -.2f);
        ns = std::chrono::duration_cast<std::chrono::nanoseconds>(Clock::now() - start).count();
    }
    std::sort(samples.begin(), samples.end());
    std::printf("INAV step timing for 50,000 calls in ns incl. timer overhead, "
                "p50 %lld, p95 %lld, p99 %lld, max %lld\n",
                samples[24999], samples[47499], samples[49499], samples.back());
}
} // namespace

int main() {
    check_controls();
    check_modes();
    check_restarts();
    std::puts("INAV 9.0.1 fixed-wing tests passed including 12,000 repeated samples");
    measure();
}
