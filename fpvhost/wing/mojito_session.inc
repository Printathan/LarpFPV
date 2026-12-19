// SPDX-License-Identifier: GPL-3.0-or-later
// Pull out of a powered skim, then make a second approach at idle. The
// larger wing typically carries enough speed to slide well beyond 3 s.
static int mojitoLandings(void) {
    const float spawn[3]={0,0,.07f}, north[4]={0,0,0,1};
    const uint32_t flying=FPV_DRONE_ARMED | FPV_DRONE_WING_AIRBORNE;
    for(int powered=1;powered>=0;--powered) {
        sticks[0]=sticks[1]=0;
        sticks[2]=sticks[4]=-1;
        CHECK(fpv_drone_reset(g_drone,spawn,north)==FPV_OK);
        RUN(600);
        sticks[4]=1; RUN(150);
        sticks[2]=.1f; RUN(650);
        if(powered) { sticks[1]=.76f; RUN(170); sticks[1]=0; }
        else sticks[2]=-1;
        int bumped=0;
        for(int ms=0;ms<6800;ms+=10) {
            float down=sample.velocity[2]; RUN(10);
            CHECK((sample.flags&flying)==flying);
            if(sample.position[2]<.12f && sample.velocity[2]>down+.12f) {
                CHECK(down<-.15f && sample.velocity[1]>16);
                bumped=1;
                break;
            }
        }
        CHECK(bumped);
        float hit=sample.position[1];
        if(powered) {
            sticks[2]=.6f; sticks[1]=-.6f; RUN(270); sticks[1]=0; RUN(3500);
            trace("GT recovery");
            CHECK((sample.flags&flying)==flying && sample.position[2]>5 && sample.position[1]>hit+50);
        } else {
            int slow=0;
            for(int ms=0;ms<20000 && (sample.flags&FPV_DRONE_WING_AIRBORNE);ms+=10) {
                CHECK(sample.flags&FPV_DRONE_ARMED);
                if(sample.speed_kmh>=3.6f || sample.position[2]>.2f) slow=0;
                else slow+=10;
                RUN(10);
            }
            printf("GT idle slide %.2f m, slow %d ms\n",sample.position[1]-hit,slow);
            CHECK(slow>=2900 && slow<3300 && sample.position[1]>hit+10);
            CHECK(!(sample.flags&flying) && sample.position[2]>.035f && sample.position[2]<.15f);
        }
    }
    return 0;
}

// Use the public preset API and the same projected props as the live Rust mod.
static int mojitoSession(void) {
    static const float north[4]={0,0,0,1}, ground[3]={0,0,.07f};
    const uint32_t both=FPV_DRONE_CHUPITO | FPV_DRONE_MOJITO_GT;
    const uint32_t flying=FPV_DRONE_ARMED | FPV_DRONE_WING_AIRBORNE;
    const uint32_t bridgeMask=0xc0000000u;
    CHECK(is_wing_preset("tbs-mojito-gt") && is_wing_preset("tbs-chupito"));
    CHECK(!is_wing_preset("freestyler-5"));
    RUN(400);
    CHECK(!(sample.flags&both) && !(g_bridge.prop_broken&bridgeMask));
    for(int i=0;i<2;i++) {
        CHECK(fpv_drone_set_preset(g_drone,"tbs-chupito")==FPV_OK);
        RUN(400);
        CHECK((sample.flags&both)==FPV_DRONE_CHUPITO && (g_bridge.prop_broken&bridgeMask)==0x80000000u);
        CHECK(!memcmp(sample.osd+30+23,"CHUPITO",7));
        CHECK(fpv_drone_set_preset(g_drone,"tbs-mojito-gt")==FPV_OK);
        RUN(500);
        trace("parked GT");
        CHECK((sample.flags&FPV_DRONE_WING_LEDS_OFF) && (g_bridge.prop_broken&0x20000000u));
        CHECK((sample.flags&both)==both && (g_bridge.prop_broken&bridgeMask)==bridgeMask);
        CHECK(g_bridge.prop_count==1 && sample.prop_blade_count==2);
        CHECK(fabsf(sample.prop_radius-.1016f)<.0001f && fabsf(sample.motors[0].position[1]+.486f)<.001f);
        CHECK(fabsf(sample.motors[0].position[2]-.016f)<.001f);
        CHECK(fabsf(sample.camera.position[1]-sample.position[1]-.392f)<.003f);
        CHECK(fabsf(sample.camera.position[2]-sample.position[2]-.008f)<.003f);
        CHECK(fabsf(sample.position[2]-.069f)<.012f);
        CHECK(!memcmp(sample.osd+30+21,"MOJITO GT",9) && !memcmp(sample.osd+23,"LARPFPV",7));
    }
    fpv_overlay_set_open(1);
    for(int i=0;i<8;i++) CHECK(fpv_overlay_render(.016f));
    fpv_overlay_set_open(0);
    sticks[4]=1; RUN(150);
    CHECK((sample.flags&flying)==FPV_DRONE_ARMED && sample.position[2]>1.48f);
    sticks[2]=.1f; RUN(2400);
    trace("GT climb");
    CHECK((sample.flags&flying)==flying && sample.position[1]>49.f && sample.position[2]>1.3f);
    CHECK(sample.motors[0].rpm>9500 && sample.motors[1].rpm==0);
    CHECK(fpv_drone_set_preset(g_drone,"tbs-chupito")==FPV_ERROR_BUSY);
    sticks[5]=1; RUN(150);
    CHECK(!memcmp(sample.osd,"INAV MANUAL",11));
    sticks[0]=.65f; RUN(220);
    CHECK(sample.elevons[0]<-.2f && sample.elevons[1]>.2f);
    float throwAtRoll[2]={sample.elevons[0],sample.elevons[1]};
    CHECK(g_bridge.prop_hubs[4]==sample.elevons[0] && g_bridge.prop_hubs[5]==sample.elevons[1]);
    sticks[0]=0;
    sticks[5]=-1;
    sticks[8]=1;
    sticks[6]=1; RUN(200);
    CHECK(!(sample.flags&FPV_DRONE_WING_LEDS_OFF) && !(g_bridge.prop_broken&0x20000000u));
    CHECK(!memcmp(sample.osd,"LOITER",6));
    sticks[7]=1; RUN(150);
    CHECK(!memcmp(sample.osd,"RTH",3));
    sticks[6]=sticks[7]=sticks[4]=-1; RUN(140);
    CHECK((sample.flags&flying)==FPV_DRONE_WING_AIRBORNE && sample.motors[0].command==0);
    CHECK(fpv_drone_set_preset(g_drone,"freestyler-5")==FPV_ERROR_BUSY);
    float before=sample.position[1];
    sticks[4]=1; RUN(150);
    CHECK((sample.flags&flying)==flying && sample.position[1]>before+1.f);
    CHECK(!memcmp(sample.osd,"INAV ACRO",9));
    sticks[2]=sticks[4]=-1; RUN(100);
    CHECK(fpv_drone_reset(g_drone,ground,north)==FPV_OK);
    RUN(350);
    CHECK(fpv_recording_count()==1);

    // Replay the GT with a different live aircraft. Its model and control
    // surfaces must come from the recording, even after a preset change.
    CHECK(fpv_drone_set_preset(g_drone,"tbs-chupito")==FPV_OK);
    RUN(500);
    CHECK((sample.flags&both)==FPV_DRONE_CHUPITO);
    fpv_recording *recording=NULL;
    CHECK(fpv_recording_open(NULL,&recording)==FPV_OK);
    fpv_recording_marker arm;
    CHECK(fpv_recording_get_marker(recording,0,&arm)==FPV_OK && arm.kind==FPV_MARKER_ARM);
    fpv_frame replay={.struct_size=sizeof replay};
    // The recording can have up to two seconds of pre-roll.
    CHECK(fpv_replay_sample(recording,arm.time+2.89,NULL,&replay)==FPV_OK);
    CHECK((replay.flags&both)==both && replay.prop_blade_count==2);
    CHECK(fabsf(replay.prop_radius-.1016f)<.0001f);
    CHECK(present_recording(&replay));
    CHECK((g_bridge.track.props.prop_broken&bridgeMask)==bridgeMask);
    CHECK((replay.flags&FPV_DRONE_WING_LEDS_OFF) && (g_bridge.track.props.prop_broken&0x20000000u));
    for(int i=0;i<2;i++) CHECK(fabsf(g_bridge.track.props.prop_hubs[4+i]-throwAtRoll[i])<.02f);
    fpv_recording_close(recording);
    CHECK(fpv_drone_set_preset(g_drone,"tbs-mojito-gt")==FPV_OK);
    CHECK(mojitoLandings()==0);
    sticks[4]=-1; RUN(150);
    CHECK(fpv_drone_set_preset(g_drone,"freestyler-5")==FPV_OK);
    RUN(800);
    CHECK(!(sample.flags&both) && g_bridge.prop_count==4 && !(g_bridge.prop_broken&bridgeMask));
    CHECK(!(sample.flags&FPV_DRONE_WING_LEDS_OFF) && !(g_bridge.prop_broken&0x20000000u));
    CHECK(fpv_drone_delete(g_drone)==FPV_OK);
    fpv_global_terminate();
    puts("PASS: Mojito GT switching, launch, controls, mid-air restart, geometry, OSD and replay.");
    return 0;
}
