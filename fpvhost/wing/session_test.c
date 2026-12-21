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
static int homeDistance(void) {
    char row[FPV_OSD_COLS+1]={0};
    int metres;
    memcpy(row,sample.osd+FPV_OSD_COLS,FPV_OSD_COLS);
    return sscanf(row,"HOME %d M",&metres)==1 ? metres : -1;
}
#include "modes_test.inc"
#include "contact_test.inc"
#include "mojito_session.inc"
#include "santa_session.inc"
// Load a partial, deliberately out-of-range layout without touching a user profile.
static const char osdProfile[] =
    "{\"chupito\":{\"osd\":{\"mode\":{\"column\":20,\"row\":99},"
    "\"name\":{\"visible\":false},\"power\":{\"visible\":false},"
    "\"homeAlways\":true,\"prompts\":{\"visible\":false},"
    "\"airspeed\":{\"column\":-8,\"row\":\"invalid\",\"visible\":1},"
    "\"groundSpeed\":{\"visible\":true},\"climb\":{\"visible\":true},"
    "\"heading\":{\"visible\":true},\"direction\":{\"visible\":true,\"column\":29,\"row\":1},"
    "\"timer\":{\"visible\":true},\"crosshair\":{\"visible\":true,\"column\":29,\"row\":3}}}}";

static int osdTest(void) {
    CHECK(fpv_drone_set_preset(g_drone,"tbs-chupito")==FPV_OK);
    RUN(550);
    CHECK(sample.video_feed.osd_rows==FPV_OSD_ROWS);
    CHECK(!memcmp(sample.osd+15*30+19,"INAV ACRO",9));
    // The pilot is independent of the hidden aircraft label.
    CHECK(!memcmp(sample.osd+23,"LARPFPV",7));
    CHECK(!memcmp(sample.osd+30+23,"       ",7));  // no direction until airborne
    CHECK(!memcmp(sample.osd+12*30,"  0 KM/H",8));  // invalid JSON fields fall back individually
    CHECK(!memcmp(sample.osd+12*30+13,"    ",4));  // hidden motor
    CHECK(!memcmp(sample.osd+6*30,"                              ",30));
    CHECK(sample.osd[3*30+29]=='+');
    sticks[4]=1; RUN(150);
    CHECK(sample.osd[6*30+4]==' ');
    sticks[2]=.1f; RUN(2300);
    CHECK(sample.flags&FPV_DRONE_ARMED);
    CHECK(!memcmp(sample.osd+12,"00:02",5));
    CHECK(!memcmp(sample.osd+30,"HOME ",5));  // also in Acro
    CHECK(!memcmp(sample.osd+30+21,"        ",8));
    CHECK(sample.osd[30+29]==0x60);  // home behind us on a straight launch
    CHECK(!memcmp(sample.osd+2*30+11,"HDG ",4));
    CHECK(!memcmp(sample.osd+13*30,"GS ",3));
    CHECK(!memcmp(sample.osd+13*30+26,"M/S",3));
    // Re-arm at cruise throttle. A second hand launch would reset the
    // timer and home vector, move the plane up and level it.
    sticks[4]=-1; RUN(150);
    CHECK(!(sample.flags&FPV_DRONE_ARMED) && sample.motors[0].command==0);
    const float height=sample.position[2], north=sample.position[1];
    sticks[4]=1; RUN(100);
    CHECK((sample.flags&FPV_DRONE_ARMED) && sample.motors[0].command>.50f);
    CHECK(fabsf(sample.position[2]-height)<.8f && sample.position[1]>north+1);
    CHECK(!memcmp(sample.osd+12,"00:02",5));
    CHECK(homeDistance()>30);
    // At idle a fresh arm command restores control without hand-launching.
    sticks[2]=sticks[4]=-1; RUN(100);
    sticks[4]=1; RUN(100);
    CHECK((sample.flags&FPV_DRONE_ARMED) && sample.motors[0].command==0);
    CHECK(sample.speed_kmh>30 && sample.position[1]>north+3);
    sticks[4]=-1; RUN(80);
    CHECK(fpv_drone_set_preset(g_drone,"freestyler-5")==FPV_ERROR_BUSY);
    const float ground[3]={17,42,.05f}, level[4]={0,0,0,1};
    CHECK(fpv_drone_reset(g_drone,ground,level)==FPV_OK);
    RUN(150);
    CHECK(fpv_drone_set_preset(g_drone,"freestyler-5")==FPV_OK);
    RUN(600);
    CHECK(!(sample.flags&FPV_DRONE_CHUPITO));
    CHECK(memcmp(sample.osd+15*30+19,"INAV ACRO",9));
    CHECK(fpv_drone_set_preset(g_drone,"tbs-chupito")==FPV_OK);
    RUN(400);
    CHECK(!memcmp(sample.osd+15*30+19,"INAV ACRO",9));
    CHECK(sample.osd[3*30+29]=='+');
    CHECK(!memcmp(sample.osd+23,"LARPFPV",7));
    CHECK(fpv_drone_delete(g_drone)==FPV_OK);
    fpv_global_terminate();
    puts("PASS: wing OSD, powered and idle re-arm, launch continuity and aircraft switching.");
    return 0;
}

// Compare a live full-throw roll and pitch with the recorded native poses.
// Seek out of order so a static, stale or input-driven hinge fails the test.
static int elevonTest(void) {
    const float spawn[3]={17,42,100}, north[4]={0,0,0,1};
    CHECK(fpv_drone_set_preset(g_drone,"tbs-chupito")==FPV_OK);
    CHECK(fpv_drone_reset(g_drone,spawn,north)==FPV_OK);
    RUN(500);
    CHECK(sample.elevons[0]==0 && sample.elevons[1]==0);
    sticks[4]=1; RUN(150);
    sticks[2]=.1f; RUN(2200);
    sticks[5]=1; RUN(150);
    CHECK(!memcmp(sample.osd,"INAV MANUAL",11));
    CHECK((sample.flags&FPV_DRONE_WING_LEDS_OFF) && (g_bridge.prop_broken&0x20000000u));
    sticks[8]=1; // AUX5 high, while Manual remains on AUX2
    sticks[0]=1; RUN(180);
    CHECK(!(sample.flags&FPV_DRONE_WING_LEDS_OFF) && !(g_bridge.prop_broken&0x20000000u));
    float roll[2]={sample.elevons[0],sample.elevons[1]};
    CHECK(roll[0]<-.75f && roll[1]>.75f);
    CHECK(g_bridge.prop_count==1 && g_bridge.prop_hubs[4]==roll[0] && g_bridge.prop_hubs[5]==roll[1]);
    sticks[8]=-1;
    sticks[0]=0; sticks[1]=-1; RUN(200);
    CHECK((sample.flags&FPV_DRONE_WING_LEDS_OFF) && (g_bridge.prop_broken&0x20000000u));
    float pitch[2]={sample.elevons[0],sample.elevons[1]};
    CHECK(pitch[0]>.55f && pitch[1]>.55f);
    CHECK(g_bridge.prop_count==1 && g_bridge.prop_hubs[4]==pitch[0] && g_bridge.prop_hubs[5]==pitch[1]);
    sticks[4]=-1; RUN(100);
    CHECK(fpv_drone_reset(g_drone,spawn,north)==FPV_OK);
    RUN(200);
    CHECK(fpv_recording_count()==1);
    fpv_recording *flight=NULL;
    CHECK(fpv_recording_open(NULL,&flight)==FPV_OK);
    for(int i=0;i<2;++i) {
        fpv_frame f={.struct_size=sizeof f};
        CHECK(fpv_replay_sample(flight,i?3.17:3.37,NULL,&f)==FPV_OK);
        CHECK((f.flags&FPV_DRONE_CHUPITO) && present_recording(&f));
        CHECK(!!(f.flags&FPV_DRONE_WING_LEDS_OFF)==!i);
        CHECK(!!(g_bridge.track.props.prop_broken&0x20000000u)==!i);
        const float *expected=i?roll:pitch;
        for(int j=0;j<2;++j) {
            CHECK(fabsf(f.elevons[j]-expected[j])<.015f);
            CHECK(g_bridge.track.props.prop_hubs[4+j]==f.elevons[j]);
            CHECK(f.motors[j+1].command==0);
        }
    }
    fpv_recording_close(flight);
    CHECK(fpv_drone_reset(g_drone,spawn,north)==FPV_OK);
    RUN(200);
    CHECK(sample.elevons[0]==0 && sample.elevons[1]==0);
    CHECK(g_bridge.prop_hubs[4]==0 && g_bridge.prop_hubs[5]==0);
    CHECK(fpv_drone_delete(g_drone)==FPV_OK);
    fpv_global_terminate();
    printf("PASS: live and replay elevons, roll %.3f/%.3f pitch %.3f/%.3f, reset.\n",
           roll[0], roll[1], pitch[0], pitch[1]);
    return 0;
}

static int glideTest(void) {
    const float spawn[3]={17,42,250}, north[4]={0,0,0,1};
    CHECK(fpv_drone_set_preset(g_drone,"tbs-chupito")==FPV_OK);
    CHECK(fpv_drone_reset(g_drone,spawn,north)==FPV_OK);
    RUN(500);
    sticks[4]=1; RUN(150);
    sticks[2]=.1f; RUN(4500);
    CHECK(sample.flags&FPV_DRONE_ARMED);
    sticks[4]=-1; RUN(4000);
    CHECK(!(sample.flags&FPV_DRONE_ARMED) && (sample.flags&FPV_DRONE_WING_AIRBORNE));
    CHECK(fpv_recording_count()==0);
    CHECK(fpv_drone_set_preset(g_drone,"freestyler-5")==FPV_ERROR_BUSY);
    RUN(14000);
    CHECK((sample.flags&FPV_DRONE_CHUPITO) && fpv_recording_count()==0);
    sticks[4]=1; RUN(4200);
    CHECK(sample.flags&FPV_DRONE_ARMED);
    sticks[4]=-1; RUN(400);
    CHECK(fpv_drone_reset(g_drone,spawn,north)==FPV_OK);
    RUN(200);
    CHECK(!(sample.flags&FPV_DRONE_WING_AIRBORNE));
    CHECK(fpv_recording_count()==1);
    fpv_recording *rec=NULL;
    fpv_recording_info info={.struct_size=sizeof info};
    CHECK(fpv_recording_open(NULL,&rec)==FPV_OK);
    CHECK(fpv_recording_get_info(rec,&info)==FPV_OK && info.duration>26);
    unsigned arms=0, cuts=0;
    for(uint32_t i=0;i<info.marker_count;i++) {
        fpv_recording_marker m;
        CHECK(fpv_recording_get_marker(rec,i,&m)==FPV_OK);
        arms+=m.kind==FPV_MARKER_ARM;
        cuts+=m.kind==FPV_MARKER_DISARM;
    }
    CHECK(arms==2 && cuts==2);
    fpv_recording_close(rec);
    CHECK(fpv_drone_set_preset(g_drone,"freestyler-5")==FPV_OK);
    CHECK(fpv_drone_delete(g_drone)==FPV_OK);
    fpv_global_terminate();
    puts("PASS: long glide, continuous replay, arm markers and aircraft lock.");
    return 0;
}

int main(int argc,char **argv) {
#ifdef _WIN32
    char data[160];
    snprintf(data,sizeof data,"chupito-test-%lu-%llu",(unsigned long)GetCurrentProcessId(),(unsigned long long)GetTickCount64());
#else
    char data[] = "wing-test-XXXXXX";
    CHECK(mkdtemp(data));
#endif
    int modes=argc>2 && !strcmp(argv[2],"modes");
    int osd=argc>2 && !strcmp(argv[2],"osd");
    int glide=argc>2 && !strcmp(argv[2],"glide");
    int elevons=argc>2 && !strcmp(argv[2],"elevons");
    int contact=argc>2 && !strcmp(argv[2],"contact");
    int gt=argc>2 && !strcmp(argv[2],"mojito");
    int quiet=argc>2 && !strcmp(argv[2],"santa-off");
    int santa=quiet || (argc>2 && !strcmp(argv[2],"santa"));
    if(modes || osd || elevons || gt || santa) {
#ifdef _WIN32
        CHECK(CreateDirectoryA(data,NULL));
#endif
        char path[200];
        snprintf(path,sizeof path,"%s/settings.json",data);
        FILE *json=fopen(path,"wb");CHECK(json);
        fputs(osd ? osdProfile : quiet ?
            "{\"hearFrom\":\"off\",\"chupito\":{\"manualAux\":1,\"loiterAux\":2,\"returnAux\":3,\"ledAux\":4}}" :
            "{\"chupito\":{\"manualAux\":1,\"loiterAux\":2,\"returnAux\":3,\"ledAux\":4}}",json);
        fclose(json);
    }
    fpv_global_config cfg;
    fpv_global_config_defaults(&cfg);
    cfg.data_dir=data;
    cfg.host_name="larp-fpv";
    cfg.host_title="LarpFPV";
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
    unsigned chupito=0, mojito=0, sleigh=0;
    for(uint32_t i=0;i<count;i++) {
        const char *name=fpv_preset_name(i);
        CHECK(name);
        chupito+=!strcmp(name,"TBS Chupito (INAV)");
        mojito+=!strcmp(name,"TBS Mojito GT (INAV)");
        sleigh+=!strcmp(name,"Santa's Sleigh");
    }
    printf("presets %u Chupito %u Mojito GT %u Santa %u\n",count,chupito,mojito,sleigh);
    CHECK(sleigh==mojito);
    if(argc>2 && (!strncmp(argv[2],"only-",5) || !strcmp(argv[2],"missing"))) {
        CHECK(count>2 && chupito==!strcmp(argv[2],"only-chupito") && mojito==!strcmp(argv[2],"only-mojito"));
        fpv_global_terminate();
        return 0;
    }
    CHECK(chupito==1 && mojito==1);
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
    if(argc>2 && !strcmp(argv[2],"era")) {
        const char *presets[] = {"itsfpv-era-5","itsfpv-era-5-osmo","freestyler-5"};
        for (int i=0;i<3;++i) {
            CHECK(fpv_drone_set_preset(g_drone,presets[i])==FPV_OK);
            RUN(200);
            CHECK(g_bridge.prop_count==4 && !(sample.flags&FPV_DRONE_CHUPITO));
            CHECK(!!(sample.flags&FPV_DRONE_ERA)==(i!=2));
            CHECK(!!(sample.flags&FPV_DRONE_ERA_NANO)==(i==1));
            CHECK(!!(g_bridge.prop_broken&(1u<<27))==(i!=2));
            CHECK(!!(g_bridge.prop_broken&(1u<<26))==(i==1));
        }
        CHECK(fpv_drone_delete(g_drone)==FPV_OK);
        fpv_global_terminate();
        puts("PASS: ERA, ERA Nano and Freestyler preset selection and model flags.");
        return 0;
    }
    if(gt) return mojitoSession();
    if(santa) return santaSession(quiet);
    if(glide) return glideTest();
    if(contact) return contactTest();
    if(elevons) return elevonTest();
    if(modes) return modesTest();
    if(osd) return osdTest();
    RUN(1200); trace("quad");
    CHECK(!(sample.flags&FPV_DRONE_CHUPITO));
    CHECK(g_bridge.prop_count==4);
    CHECK(fpv_drone_set_preset(g_drone,"tbs-chupito")==FPV_OK);
    RUN(400); trace("wing");
    CHECK(!memcmp(sample.osd+23,"LARPFPV",7));
    CHECK(!memcmp(sample.osd+30+23,"CHUPITO",7));
    fpv_overlay_set_open(1);
    for (int i=0;i<8;i++) CHECK(fpv_overlay_render(.016f));
    fpv_overlay_set_open(0);
    CHECK(sample.flags&FPV_DRONE_CHUPITO);
    CHECK(g_bridge.prop_count==1 && (g_bridge.prop_broken>>31));
    CHECK(!(sample.flags&FPV_DRONE_WING_LEDS_OFF) && !(g_bridge.prop_broken&0x20000000u));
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
    // Allow for the unpowered glide, skid and three seconds at rest.
    sticks[4]=-1;
    for (int ms=0;ms<15000 && (sample.flags&FPV_DRONE_WING_AIRBORNE);ms+=100) { RUN(100); }
    RUN(200);trace("landed");
    CHECK(!(sample.flags&FPV_DRONE_WING_AIRBORNE));
    CHECK(sample.position[2]>.023f && sample.position[2]<.10f);
    CHECK(sample.elevons[0]==0 && sample.elevons[1]==0);
    // Coming to rest ends the in-flight exception. Lowering throttle while
    // the switch is still high must not lift the wing again.
    sticks[2]=.1f; sticks[4]=1; RUN(100);
    CHECK(!(sample.flags&FPV_DRONE_ARMED) && sample.position[2]<.10f);
    sticks[2]=-1; RUN(100);
    CHECK(!(sample.flags&FPV_DRONE_ARMED) && sample.position[2]<.10f);
    sticks[4]=-1; RUN(100);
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
