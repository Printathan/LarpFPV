// SPDX-License-Identifier: GPL-3.0-or-later
// Offline with a private profile. No game, device, network or user settings.
#include "../fpvhost.c"
#define CHECK(condition) do { if (!(condition)) { fprintf(stderr,"FAILED line %d: %s (%s)\n", __LINE__,#condition,fpv_last_error()); return 1; } } while (0)
static fpv_frame sample;
static float sticks[FPV_CHANNEL_COUNT];
static int advance(int n) {
    for (int i=0;i<n;i++) {
        fpv_input_set_channels(sticks,FPV_CHANNEL_COUNT);
        CHECK(fpv_step(.001f)==FPV_OK);
        CHECK(fpv_drone_tick(g_drone,.001f,&sample)==FPV_OK);
        CHECK(isfinite(sample.position[0]+sample.position[1]+sample.position[2]+sample.speed_kmh));
    }
    publish_props(&sample,&sample.camera);
    return 0;
}
#define RUN(n) CHECK(advance(n)==0)
static void trace(const char *stage) {
    printf("%s xyz %.2f %.2f %.2f, %.2f km/h, armed %d, flag %x, RPM %.0f, prop_count %u, OSD %.16s\n",stage,
      sample.position[0],sample.position[1],sample.position[2], sample.speed_kmh, !!(sample.flags&FPV_DRONE_ARMED),sample.flags,
      sample.motors[0].rpm,g_bridge.prop_count,sample.osd);
}
#include "modes_test.inc"
int main(int argc,char **argv) {
    char data[160];
    snprintf(data,sizeof data,"chupito-test-%lu-%llu",(unsigned long)GetCurrentProcessId(),(unsigned long long)GetTickCount64());
    int modes=argc>2 && !strcmp(argv[2],"modes");
    if(modes) {
        CHECK(CreateDirectoryA(data,NULL));
        char path[200];
        snprintf(path,sizeof path,"%s/settings.json",data);
        FILE *json=fopen(path,"wb");CHECK(json);
        fputs("{\"chupito\":{\"manualAux\":1,\"loiterAux\":2,\"returnAux\":3}}",json);
        fclose(json);
    }
    fpv_global_config cfg;
    fpv_global_config_defaults(&cfg);
    cfg.data_dir=data;
    cfg.host_name="larp-fpv";
    cfg.coords.right=FPV_AXIS_POS_X;
    cfg.coords.forward=FPV_AXIS_POS_Y;
    cfg.coords.up=FPV_AXIS_POS_Z;
    cfg.coords.units_per_meter=1;
    cfg.flags=FPV_INIT_NO_DEVICE_INPUT|FPV_INIT_NO_CONFIGURATOR|FPV_INIT_NO_PLAYBACK|FPV_INIT_VIDEO_FEED;
    cfg.timing=FPV_TIMING_MANUAL;
    cfg.sim_rate_hz=argc>1 ? atoi(argv[1]) : 1000;
    CHECK(fpv_global_init(&cfg)==FPV_OK);
    fpv_sim_set_options(FPV_SIM_NO_DAMAGE|FPV_SIM_NO_BATTERY_DRAIN);
    uint32_t count=fpv_preset_count();
    printf("presets %u last %s\n",count,fpv_preset_name(count-1));
    int installed=count && strstr(fpv_preset_name(count-1),"Chupito");
    if(argc>2 && !modes) {CHECK(!installed);fpv_global_terminate();return 0;}
    CHECK(installed);
    fpv_overlay_set_display(1080,800,1.f);
    fpv_overlay_set_embedded(1);
    fpv_overlay_set_open(1);
    for(int i=0; i<8; ++i) CHECK(fpv_overlay_render(.016f));
    fpv_overlay_set_open(0);
    static const float floor_xyz[]={-1000,-1000,0, 1000,-1000,0, 1000,1000,0, -1000,1000,0};
    static const uint32_t indexes[]={0,1,2,0,2,3};
    fpv_mesh floor_mesh={.positions=floor_xyz,.vertex_count=4,.indices=indexes,.triangle_count=2};
    CHECK(fpv_static_surfaces_load(&floor_mesh,1)==FPV_OK);
    fpv_drone_desc desc;
    fpv_drone_desc_defaults(&desc);
    desc.position[2]=.02f;
    desc.preset="freestyler-5";
    CHECK(fpv_drone_create(&desc,&g_drone)==FPV_OK);
    sticks[2]=-1; for (int i=4;i<FPV_CHANNEL_COUNT;i++)sticks[i]=-1;
    sample.struct_size=sizeof sample;
    if(modes) return modesTest();
    RUN(1200); trace("quad");
    CHECK(!(sample.flags&FPV_DRONE_CHUPITO));
    CHECK(g_bridge.prop_count==4);
    CHECK(fpv_drone_set_preset(g_drone,"tbs-chupito")==FPV_OK);
    RUN(400); trace("wing");
    fpv_overlay_set_open(1);
    for (int i=0;i<8;i++) CHECK(fpv_overlay_render(.016f));
    fpv_overlay_set_open(0);
    CHECK(sample.flags&FPV_DRONE_CHUPITO);
    CHECK(g_bridge.prop_count==1 && (g_bridge.prop_broken>>31));
    CHECK(sample.position[2]>.025f && sample.position[2]<.085f);
    sticks[4]=1;sticks[2]=.5f;RUN(100);
    CHECK(!(sample.flags&FPV_DRONE_ARMED));
    sticks[4]=sticks[2]=-1; RUN(80);sticks[4]=1; RUN(250);trace("held");
    CHECK((sample.flags&FPV_DRONE_ARMED)&&sample.position[2]>1.45f && sample.speed_kmh<.01f);
    sticks[2]=.1f; RUN(2000); trace("air");
    CHECK(sample.position[1]>27 && sample.position[2]>1 && sample.motors[0].rpm>10000);
    CHECK(sample.motors[1].rpm==0 && sample.motors[2].rpm==0 && sample.motors[3].rpm==0);
    float before=sample.position[1];
    fpv_set_paused(1);RUN(200);
    CHECK(fabsf(sample.position[1]-before)<.04f);
    fpv_set_paused(0);
    sticks[0]=.5f;RUN(280); trace("bank");
    CHECK(sample.camera.right[2]<-.02f);
    sticks[0]=0; sticks[2]=-1;RUN(1000);trace("glide");
    CHECK(sample.motors[0].rpm<5 && sample.speed_kmh>30 && sample.position[1]>before+10);
    sticks[4]=-1;RUN(10000);trace("landed");
    CHECK(sample.position[2]>.023f && sample.position[2]<.10f);
    CHECK(fpv_recording_count()>0);
    fpv_replay_set_available(1);
    CHECK(fpv_replay_play(NULL)==FPV_OK);
    RUN(4);
    CHECK((sample.flags & FPV_DRONE_REPLAY) && (sample.flags & FPV_DRONE_CHUPITO));
    CHECK(sample.prop_radius>.06f && present_recording(&sample));
    CHECK(g_bridge.track.props.prop_broken>>31);
    fpv_replay_stop();
    RUN(300);
    for(int repeat=0;repeat<3;repeat++){
        CHECK(fpv_drone_set_preset(g_drone,repeat==1?"betafpv-air65-ii":"freestyler-5")==FPV_OK);
        RUN(600);trace("return");
        CHECK(sample.position[2]>.004f && sample.position[2]<.15f);
        CHECK(!(sample.flags&(FPV_DRONE_CHUPITO|FPV_DRONE_ARMED)) && g_bridge.prop_count==4);
        CHECK(fpv_drone_set_preset(g_drone,"tbs-chupito")==FPV_OK);
        RUN(300);
        CHECK((sample.flags&FPV_DRONE_CHUPITO) && sample.position[2]>.02f && sample.position[2]<.1f);
    }
    CHECK(fpv_drone_set_preset(g_drone,"freestyler-5")==FPV_OK);
    RUN(1500); sticks[4]=1;RUN(400);sticks[2]=.05f;RUN(600);trace("quad takeoff");
    CHECK((sample.flags&FPV_DRONE_ARMED) && sample.position[2]>.30f);
    CHECK(fpv_drone_delete(g_drone)==FPV_OK);
    fpv_global_terminate();
    puts("PASS: quad -> wing -> quads, arm, hand launch, pause, roll, glide and landing.");
    return 0;
}
