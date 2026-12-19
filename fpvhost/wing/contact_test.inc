// SPDX-License-Identifier: GPL-3.0-or-later
// Exercise contacts through the public API with real INAV and JSBSim steps.
static int launchForContact(void) {
    const float spawn[3]={0,0,.05f}, north[4]={0,0,0,1};
    sticks[2]=sticks[4]=-1;
    CHECK(fpv_drone_reset(g_drone,spawn,north)==FPV_OK);
    RUN(500);
    sticks[4]=1; RUN(150);
    sticks[2]=.1f; RUN(500);
    CHECK((sample.flags&FPV_DRONE_ARMED) && sample.velocity[1]>14);
    return 0;
}

static int flyIntoWall(float x1, float y1, float x2, float y2, uint32_t *id) {
    const float xyz[]={x1,y1,0, x2,y2,12, x2,y2,0, x1,y1,0, x1,y1,12, x2,y2,12};
    fpv_mesh wall={.positions=xyz,.vertex_count=6,.triangle_count=2};
    fpv_transform pose={.rotation={0,0,0,1}};
    CHECK(fpv_surface_object_create(&wall,&pose,id)==FPV_OK);
    CHECK(launchForContact()==0);
    for (int ms=0;ms<600 && !sample.impact_count;ms++) { RUN(1); }
    CHECK(sample.impact_count && sample.impacts[0].object_id==*id);
    if (y1==y2) CHECK(sample.impacts[0].speed>12);
    else CHECK(sample.impacts[0].speed<4 && sample.impacts[0].position[0]>.32f);
    RUN(100);
    return 0;
}

static int contactTest(void) {
    const unsigned active=FPV_DRONE_ARMED|FPV_DRONE_WING_AIRBORNE;
    CHECK(fpv_drone_set_preset(g_drone,"tbs-chupito")==FPV_OK);

    // A shallow pass at ~19 m/s forward and ~0.7 m/s down. Below the
    // impact-event threshold, verify contact by the bump in vertical speed.
    CHECK(launchForContact()==0);
    sticks[1]=.79f; RUN(200); sticks[1]=0;
    int bumped=0;
    for (int ms=0;ms<3000;ms+=10) {
        float vz=sample.velocity[2];
        RUN(10);
        CHECK((sample.flags&active)==active);
        if (sample.position[2]<.08f && sample.velocity[2]>vz+.15f) {
            CHECK(vz<-.2f && vz>-1.5f && sample.velocity[1]>15);
            bumped=1;
            break;
        }
    }
    CHECK(bumped);
    trace("graze");
    float touch=sample.position[1];
    sticks[2]=.6f; sticks[1]=-.45f; RUN(180); sticks[1]=0; RUN(3200);
    trace("recovered");
    CHECK((sample.flags&active)==active && sample.motors[0].command>.5f);
    CHECK(sample.position[2]>.5f && sample.position[1]>touch+20);
    CHECK(fpv_recording_count()==0);

    // A power-off approach should slide before the three-second stop timer.
    CHECK(launchForContact()==0);
    sticks[2]=-1;
    for (int ms=0;ms<6000 && !sample.impact_count;ms++) { RUN(1); }
    CHECK(sample.impact_count && sample.velocity[1]>7);
    touch=sample.position[1];
    int slow=0;
    for (int ms=0;ms<15000 && (sample.flags&FPV_DRONE_WING_AIRBORNE);ms+=10) {
        CHECK(sample.flags&FPV_DRONE_ARMED);
        if (sample.speed_kmh>=3.6f || sample.position[2]>.2f) slow=0;
        else slow+=10;
        RUN(10);
    }
    printf("Slide %.2f m, slow %d ms\n",sample.position[1]-touch,slow);
    CHECK(sample.position[1]>touch+1 && slow>=2900 && slow<3600);
    CHECK(!(sample.flags&active) && sample.position[2]>.02f && sample.position[2]<.2f);
    RUN(200);
    CHECK(!(sample.flags&active) && sample.position[2]<.2f);
    sticks[4]=-1; RUN(100); sticks[4]=1; RUN(150);
    CHECK((sample.flags&active)==FPV_DRONE_ARMED && sample.position[2]>1.4f);

    // Graze the right tip on a wall angled seven degrees across our path.
    // The wing should veer left, roll or yaw and retain forward speed.
    uint32_t wall;
    CHECK(flyIntoWall(.88f,8,-.08f,16,&wall)==0);
    trace("wingtip");
    CHECK((sample.flags&active)==active && sample.position[0]<-.04f && sample.velocity[1]>10);
    CHECK(fabsf(sample.camera.right[2])>.01f || fabsf(sample.camera.forward[0])>.03f);
    CHECK(fpv_surface_object_delete(wall)==FPV_OK);

    // At the same approach speed, a head-on hit should shed momentum.
    CHECK(flyIntoWall(10,12,-10,12,&wall)==0);
    trace("wall");
    CHECK((sample.flags&active)==active && sample.position[1]<12 && sample.velocity[1]<5);
    sticks[2]=-1;
    int tumbled=0;
    for (int ms=0;ms<1500;ms+=10) {
        RUN(10);
        CHECK((sample.flags&active)==active && sample.position[1]<12);
        if (sample.camera.up[2]<0) tumbled=1;
    }
    CHECK(tumbled);
    RUN(4500);
    trace("settled");
    CHECK(!(sample.flags&active) && sample.position[1]<12 && sample.position[2]<.2f);
    CHECK(fpv_surface_object_delete(wall)==FPV_OK);
    CHECK(fpv_drone_delete(g_drone)==FPV_OK);
    fpv_global_terminate();
    puts("PASS: shallow graze, recovery, skid, timed stop, rearm, wingtip and wall strikes.");
    return 0;
}
