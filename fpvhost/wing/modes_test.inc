// SPDX-License-Identifier: GPL-3.0-or-later
// Exercise the actual input manager, option loading, wind switch, navigation
// and OSD without devices or an in-game camera.
static void saveWindForTest(int v) { (void)v; }
static int modesTest(void) {
    static const float spawn[3]={17,42,.05f};
    static const float north[4]={0,0,0,1};
    fpv_wind weather;
    fpv_wind_defaults(&weather);
    weather.velocity[0]=4;
    weather.turbulence=0;
    weather.flags=FPV_WIND_NO_SHELTER;
    CHECK(fpv_wind_set(&weather)==FPV_OK);
    CHECK(fpv_drone_set_preset(g_drone,"tbs-chupito")==FPV_OK);
    float dx[2];
    for (int wind=0;wind<=1;++wind) {
        fpv_wind_use_host_switch(wind,saveWindForTest);
        sticks[2]=sticks[4]=-1;
        CHECK(fpv_drone_reset(g_drone,spawn,north)==FPV_OK);
        RUN(550);
        CHECK(!memcmp(sample.osd,"INAV ACRO",9));
        sticks[4]=1;RUN(150);
        sticks[2]=.1f;RUN(4200);
        CHECK(sample.flags&FPV_DRONE_ARMED);
        dx[wind]=sample.position[0]-spawn[0];
        printf("Wind %d measured %.2f m/s displacement %.2f m\n",wind,sample.wind[0],dx[wind]);
        if (wind) CHECK(sample.wind[0]>2.f);
        else CHECK(fabsf(sample.wind[0])<.001f);
    }
    CHECK(fabsf(dx[0])<.4f && dx[1]-dx[0]>2);
    // In-flight switch off and back on, without another launch.
    fpv_wind_use_host_switch(0,saveWindForTest);RUN(200);CHECK(fabsf(sample.wind[0])<.001f);
    fpv_wind_use_host_switch(1,saveWindForTest);RUN(200);CHECK(sample.wind[0]>2);
    sticks[5]=1;RUN(180);trace("manual");CHECK(!memcmp(sample.osd,"INAV MANUAL",11));
    sticks[6]=1;RUN(120);trace("loiter");CHECK(!memcmp(sample.osd,"LOITER",6));
    float x=sample.position[0],y=sample.position[1],h=sample.position[2];
    RUN(35000);trace("local orbit");
    float radius=hypotf(sample.position[0]-x,sample.position[1]-y);
    CHECK(fabsf(radius-55)<9 && fabsf(sample.position[2]-h)<4);
    sticks[7]=1;
    RUN(42000);trace("home orbit");
    radius=hypotf(sample.position[0]-spawn[0],sample.position[1]-spawn[1]);
    CHECK(!memcmp(sample.osd,"RTH ORBIT",9));
    CHECK(fabsf(radius-55)<9 && fabsf(sample.position[2]-41.55f)<4);
    sticks[7]=-1;RUN(180);CHECK(!memcmp(sample.osd,"LOITER",6));
    sticks[6]=-1;RUN(180);CHECK(!memcmp(sample.osd,"INAV MANUAL",11));
    sticks[5]=-1;RUN(180);CHECK(!memcmp(sample.osd,"INAV ACRO",9));
    sticks[7]=1;RUN(300);CHECK(!memcmp(sample.osd,"RTH",3));
    sticks[4]=-1;RUN(500);
    CHECK(!(sample.flags&FPV_DRONE_ARMED) && sample.motors[0].command==0 && memcmp(sample.osd,"RTH",3));
    // A fresh arm switch resumes navigation using the original launch.
    sticks[4]=1;RUN(250);
    CHECK((sample.flags&FPV_DRONE_ARMED) && !memcmp(sample.osd,"RTH",3));
    CHECK(homeDistance()>35);
    sticks[7]=-1;
    // Simulate a dropped link, then restore it with the switch still high.
    const float remote[3]={17,-60000,2};
    CHECK(fpv_drone_set_pilot_position(g_drone,remote)==FPV_OK);RUN(800);
    CHECK((sample.flags&FPV_DRONE_FAILSAFE) && !(sample.flags&FPV_DRONE_ARMED));
    CHECK(fpv_drone_set_pilot_position(g_drone,spawn)==FPV_OK);RUN(600);
    CHECK(!(sample.flags&(FPV_DRONE_FAILSAFE|FPV_DRONE_ARMED)) && sample.motors[0].command==0);
    sticks[4]=-1;RUN(100);
    sticks[4]=1;RUN(150);
    CHECK((sample.flags&FPV_DRONE_ARMED) && sample.motors[0].command>.50f);
    // A reset must not treat a high switch as permission to launch.
    sticks[2]=-1;
    CHECK(fpv_drone_reset(g_drone,spawn,north)==FPV_OK);RUN(400);
    CHECK(!(sample.flags&FPV_DRONE_ARMED) && !memcmp(sample.osd,"INAV ACRO",9));
    sticks[4]=-1;RUN(100);
    CHECK(fpv_drone_set_preset(g_drone,"freestyler-5")==FPV_OK);RUN(500);
    CHECK(!(sample.flags&FPV_DRONE_CHUPITO) && g_bridge.prop_count==4);
    CHECK(fpv_drone_delete(g_drone)==FPV_OK);
    fpv_global_terminate();
    puts("PASS: live wing wind control, AUX priority, Loiter, RTH, airborne re-arm, signal loss and reset.");
    return 0;
}
