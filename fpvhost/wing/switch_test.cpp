// SPDX-License-Identifier: GPL-3.0-or-later
#include "wing_controls.h"
#include <array>
#include <cstdio>
#define CHECK(x) do { if (!(x)) { std::fprintf(stderr, "line %d: %s\n", __LINE__, #x); return 1; } } while(0)
using namespace fpv;

int main() {
    CHECK(std::string_view(wingPilotName("Pilot123").data())=="PILOT12");
    // Heading increases clockwise. The font orders its arrows counterclockwise.
    constexpr float sector=3.14159265f/8;
    const uint8_t directions[] = {0x68,0x67,0x66,0x65,0x64,0x63,0x62,0x61,
                                  0x60,0x6f,0x6e,0x6d,0x6c,0x6b,0x6a,0x69};
    for (int i=-16;i<32;++i) {
        CHECK(wingHomeArrow((i-.49f)*sector)==directions[(i+16)%16]);
        CHECK(wingHomeArrow((i+.49f)*sector)==directions[(i+16)%16]);
    }

    struct Binding { int axis=-1, button=-1; };
    struct Mapping { Binding channels[10]{}; } map;
    struct Device { std::array<float,8> axes{}; std::array<uint8_t,16> buttons{}; } device;
    for(int i=0;i<5;++i) map.channels[i].axis=i;
    map.channels[7].axis=5; // AUX4
    map.channels[9].button=3;
    device.axes[4]=device.axes[5]=device.axes[6]=1;
    device.buttons[0]=device.buttons[3]=1;
    float channels[10]={};
    channels[4]=channels[7]=1;
    WingSwitches switches;
    switches.populate(device,map,channels);
    using S=WingSwitches;
    CHECK(switches.high==(S::bit(3)|S::bit(firstAxis+6)|S::bit(firstButton)));
    CHECK(switches.available&S::bit(5));
    CHECK(!(switches.available&S::bit(firstButton+3)));
    for(int i=0;i<6;++i) CHECK(!(switches.available&S::bit(firstAxis+i)));

    WingPanel ui;
    WingSettings p;
    WingSelector input;
    auto read=[&](bool flying=true){return input.select(ui,p,channels+5,flying);};
    ui.radio=true; ui.high=switches.high;
    CHECK(read()==WingMode::Acro);
    ui.available=switches.available;
    CHECK(!ui.ledsOff(p.ledAux) && !ui.ledsOff(2) && !ui.ledsOff(lastSwitch+1));
    for (int id : {3,firstAxis+6,firstButton}) {
        CHECK(!ui.ledsOff(id));
        ui.high=switches.high & ~S::bit(id);
        CHECK(ui.ledsOff(id) && read()==WingMode::Acro);
        ui.radio=false;
        CHECK(!ui.ledsOff(id));
        ui.radio=true;
        ui.high=switches.high;
        CHECK(!ui.ledsOff(id));
    }
    p.returnAux=firstButton; p.loiterAux=3; p.manualAux=firstAxis+6;
    CHECK(p.usedForFlight(3) && p.usedForFlight(firstButton) && p.usedForFlight(firstAxis+6));
    CHECK(!p.usedForFlight(5) && !p.usedForFlight(0));
    auto duplicate=map;
    duplicate.channels[5].axis=5;   // AUX2 shares the Loiter switch on AUX4.
    duplicate.channels[6].axis=4;   // AUX3 shares the arm switch.
    ui.publish(p);
    ui.reserved=S::reserved(duplicate,ui.flightChannels.load());
    CHECK(ui.reserved==(S::bit(1)|S::bit(2)|S::bit(3)));
    ui.available=~uint64_t(0);
    CHECK(!ui.ledsOff(1) && !ui.ledsOff(2) && ui.ledsOff(5));
    duplicate.channels[7].axis=-1; duplicate.channels[7].button=3;
    CHECK(S::reserved(duplicate,p.flightChannels()) & S::bit(5));
    ui.reserved=0;
    ui.available=switches.available;
    CHECK(read(false)==WingMode::Manual);
    CHECK(read()==WingMode::Return && ui.overrideAux==firstButton);
    ui.high=S::bit(firstAxis+6);
    CHECK(read()==WingMode::Loiter);
    channels[7]=0;
    CHECK(read()==WingMode::Manual);
    ui.high=0; ui.buttons=1u<<11;
    CHECK(read()==WingMode::Acro);
    ui.radio=false;
    CHECK(read()==WingMode::Acro); // holding during source change
    ui.buttons=0; ui.selected=int(WingMode::Manual);
    CHECK(read()==WingMode::Manual);
    ui.buttons=1u<<11;
    for(int i=0;i<250;++i) CHECK(read()==WingMode::Return);
    ui.buttons=0; CHECK(read()==WingMode::Return);
    ui.buttons=1u<<11; CHECK(read()==WingMode::Manual);
    p.pad=4; ui.buttons=1u<<14;
    CHECK(read()==WingMode::Manual); // remapping while held
    ui.buttons=1u<<11; CHECK(read()==WingMode::Manual);
    ui.buttons=1u<<14; CHECK(read()==WingMode::Return);
    CHECK(read(false)==WingMode::Manual);
    ui.stop(); p.pad=0; ui.buttons=0;
    CHECK(read()==WingMode::Acro);
    ui.buttons=~uint32_t(0); CHECK(read()==WingMode::Acro);
    std::puts("PASS: wing radio mapping, spare controls, mode priority, gamepad edge, remapping, disarm.");
}
